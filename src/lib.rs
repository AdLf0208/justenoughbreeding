//! Just Enough Breeding for Horizon — the taming and breeding viewer pages.
//!
//! Upstream is a JEI/REI/EMI plugin; the Horizon SDK has no JEI plugin surface
//! (see `notes.md`), so the two first families are mapped onto Horizon's own
//! recipe viewer: `justenoughbreeding:taming` and `justenoughbreeding:breeding`
//! recipe types with object-preserving serializers, the carried vanilla recipe
//! data, and one two-tab page submitted through `panel_recipes` while a
//! container screen is open.
//!
//! | Upstream | Here |
//! |---|---|
//! | `recipe/TamingRecipe` + `TamingSerializer` | the raw recipe type, parsed by [`runtime`] |
//! | `recipe/BreedingRecipe` + `BreedingSerializer` | the raw recipe type, parsed by [`runtime`] |
//! | `jei/TamingCategory`, `jei/BreedingCategory` | a [`RecipeView`] per recipe on the active tab |
//! | `JEIPlugin#registerRecipes` | the recipe tables read with `recipes_of_type` |
//! | the viewer's mob widget | the mob id as the view's note line |
//!
//! The rules live in [`runtime`], tested without the game; this file only
//! resolves host values and submits the active page.

use std::sync::{Mutex, MutexGuard, PoisonError};

use mod_api::{
    self, ClientHost, ClientTickPostEvent, Command, CommandArgumentValue, Flow, Hooks, Host,
    PanelEvent, PanelEventEvent, PanelStyle, Recipe, RecipeLayout, RecipeResult, RecipeView,
    RegisterCommandsEvent, Registrar, RegistrationContext, RunModCommandEvent, ServerHost, Stack,
    Text,
};

pub mod runtime;

use runtime::{
    BREEDING_TITLE, BREEDING_TYPE, BreedingRecipe, BreedingView, IngredientRef, MOD_ID,
    RECIPE_TYPE, TAMING_TITLE, TamingRecipe, TamingView,
};

/// The readout command, a harness aid upstream does not have.
const TAMING_COMMAND: &str = "justenoughbreeding taming [kind:id]";
const COMMAND_LEVEL: u8 = 2;
/// The two tabs on the one panel: Taming first, Breeding second.
const TAB_COUNT: usize = 2;

/// The state the hooks share: what was last submitted to the panel, the
/// signature that keeps it from being resubmitted every tick, and the tab the
/// player picked.
#[derive(Default)]
struct Panel {
    line: Mutex<String>,
    submitted: Mutex<String>,
    active: Mutex<u32>,
}

#[derive(Default)]
struct Mod {
    panel: Panel,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Parse every recipe of one type; a refused file is skipped, as the game
/// skips a recipe it cannot parse.
fn parse_taming_all(raw: &[Recipe]) -> (Vec<TamingRecipe>, usize) {
    let mut recipes = Vec::new();
    let mut refused = 0;
    for recipe in raw {
        match runtime::parse_taming(&recipe.id, &recipe.json) {
            Ok(taming) => recipes.push(taming),
            Err(_) => refused += 1,
        }
    }
    runtime::sort_recipes(&mut recipes);
    (recipes, refused)
}

fn parse_breeding_all(raw: &[Recipe]) -> (Vec<BreedingRecipe>, usize) {
    let mut recipes = Vec::new();
    let mut refused = 0;
    for recipe in raw {
        match runtime::parse_breeding(&recipe.id, &recipe.json) {
            Ok(breeding) => recipes.push(breeding),
            Err(_) => refused += 1,
        }
    }
    runtime::sort_breeding(&mut recipes);
    (recipes, refused)
}

/// Resolve one ingredient to the stacks the panel draws.
fn stacks(host: &dyn Host, ingredient: &IngredientRef) -> Vec<Stack> {
    let Ok(Some(ingredient)) = host.recipe_ingredient(&ingredient.json()) else {
        return Vec::new();
    };
    let Ok(keys) = ingredient.item_keys(host) else {
        return Vec::new();
    };
    keys.iter()
        .map(|key| Stack {
            item: *key,
            count: 1,
            components: String::new(),
        })
        .collect()
}

/// The file's spawn eggs, or the entity's own `<entity>_spawn_egg` when the
/// file names none (upstream's `getSpawnEggItem` fallback, resolved by name).
fn with_spawn_egg(host: &dyn Host, mut recipe: TamingRecipe) -> TamingRecipe {
    if recipe.spawn_eggs.is_empty()
        && let Ok(id) = mod_api::Identifier::parse(&format!("{}_spawn_egg", recipe.entity))
        && host.item_key(&id).is_some()
    {
        recipe.spawn_eggs.push(IngredientRef::Item(id.to_string()));
    }
    recipe
}

fn with_breeding_spawn_egg(host: &dyn Host, mut recipe: BreedingRecipe) -> BreedingRecipe {
    if recipe.spawn_eggs.is_empty()
        && let Ok(id) = mod_api::Identifier::parse(&format!("{}_spawn_egg", recipe.entity))
        && host.item_key(&id).is_some()
    {
        recipe.spawn_eggs.push(IngredientRef::Item(id.to_string()));
    }
    recipe
}

/// Build one `RecipeView` from resolved input slots and result stacks.
fn recipe_view(slots: Vec<Vec<Stack>>, results: Vec<Stack>, note: &str) -> RecipeView {
    let results = if results.is_empty() {
        Vec::new()
    } else {
        vec![RecipeResult::new(results)]
    };
    let mut view = RecipeView::new(RecipeLayout::Single, slots, results);
    view.note = note.to_owned();
    view.action = Some(false);
    view
}

fn slot_stacks(
    host: &dyn Host,
    inputs: &[IngredientRef],
    extra: &[IngredientRef],
) -> Vec<Vec<Stack>> {
    let mut slots = Vec::new();
    for ingredient in [inputs, extra] {
        if ingredient.is_empty() {
            continue;
        }
        let resolved: Vec<Stack> = ingredient
            .iter()
            .flat_map(|item| stacks(host, item))
            .collect();
        if !resolved.is_empty() {
            slots.push(resolved);
        }
    }
    slots
}

/// The taming tab's views: the taming items cycling in a slot, extra inputs
/// in a second, spawn eggs as results, the mob id as the note line.
fn taming_views(host: &dyn Host, recipes: &[TamingRecipe]) -> Vec<RecipeView> {
    recipes
        .iter()
        .map(|recipe| {
            let view: TamingView = runtime::view(recipe);
            let slots = slot_stacks(host, &view.inputs, &view.extra_inputs);
            let results: Vec<Stack> = view
                .results
                .iter()
                .flat_map(|item| stacks(host, item))
                .collect();
            recipe_view(slots, results, view.note())
        })
        .collect()
}

/// The breeding tab's views: the breeding food cycling in a slot, extra inputs
/// in a second, spawn eggs and special outputs as results.
fn breeding_views(host: &dyn Host, recipes: &[BreedingRecipe]) -> Vec<RecipeView> {
    recipes
        .iter()
        .map(|recipe| {
            let view: BreedingView = runtime::breeding_view(recipe);
            let slots = slot_stacks(host, &view.inputs, &view.extra_inputs);
            let results: Vec<Stack> = view
                .results
                .iter()
                .flat_map(|item| stacks(host, item))
                .collect();
            recipe_view(slots, results, view.note())
        })
        .collect()
}

/// The resolved item id of the cow's breeding food (`minecraft:wheat`), or
/// `none` when the recipe or item cannot be resolved.
fn cow_food(host: &dyn Host, recipes: &[BreedingRecipe]) -> String {
    runtime::cow_food_ref(recipes)
        .and_then(|ingredient| stacks(host, &ingredient).into_iter().next())
        .map(|stack| stack.item.id(host))
        .filter(|id| !id.is_empty())
        .unwrap_or_else(|| "none".to_owned())
}

/// Submit the active tab's page once per screen, recipe set and tab choice.
fn submit(
    panel: &Panel,
    host: &mut dyn ClientHost,
    screen_id: &str,
    screen_menu: &str,
    taming: &[TamingRecipe],
    breeding: &[BreedingRecipe],
) {
    let active = *lock(&panel.active);
    let ids: String = taming
        .iter()
        .map(|recipe| recipe.id.as_str())
        .chain(breeding.iter().map(|recipe| recipe.id.as_str()))
        .collect::<Vec<_>>()
        .join(",");
    let signature = format!("{screen_id}|{screen_menu}|{active}|{ids}");
    if *lock(&panel.submitted) == signature {
        return;
    }
    let taming_icon =
        runtime::tab_icon(taming).and_then(|icon| stacks(host, &icon).into_iter().next());
    let breeding_icon = runtime::breeding_tab_icon(breeding)
        .and_then(|icon| stacks(host, &icon).into_iter().next());
    let (Some(taming_icon), Some(breeding_icon)) = (taming_icon, breeding_icon) else {
        return;
    };
    let (title, views, fallback_first) = match active {
        1 => (
            BREEDING_TITLE,
            breeding_views(host, breeding),
            breeding.first().map(|recipe| recipe.entity.as_str()),
        ),
        _ => (
            TAMING_TITLE,
            taming_views(host, taming),
            taming.first().map(|recipe| recipe.entity.as_str()),
        ),
    };
    let views_len = views.len();
    let first: Option<String> = views
        .first()
        .map(|view| view.note.clone())
        .or_else(|| fallback_first.map(str::to_owned));
    host.panel_style(MOD_ID, PanelStyle::Viewer);
    host.panel_recipes(
        MOD_ID,
        title,
        vec![taming_icon, breeding_icon],
        active,
        views,
    );
    *lock(&panel.submitted) = signature;
    *lock(&panel.line) = runtime::panel_line(title, TAB_COUNT, active, views_len, first.as_deref());
}

#[mod_api::horizon_mod]
impl Hooks for Mod {
    fn register(&self, r: &mut dyn Registrar, _context: &RegistrationContext) {
        r.register_recipe_type(RECIPE_TYPE);
        r.register_raw_recipe_serializer(RECIPE_TYPE, RECIPE_TYPE);
        r.register_recipe_type(BREEDING_TYPE);
        r.register_raw_recipe_serializer(BREEDING_TYPE, BREEDING_TYPE);
    }

    fn register_commands(&self, _host: &mut dyn ServerHost, event: &mut RegisterCommandsEvent<'_>) {
        event
            .commands
            .push(Command::op(TAMING_COMMAND, COMMAND_LEVEL));
    }

    /// `/justenoughbreeding taming [kind]`: the parsed page as one line.
    fn run_mod_command(
        &self,
        host: &mut dyn ServerHost,
        event: &mut RunModCommandEvent<'_>,
    ) -> Flow {
        let literals: Vec<&str> = event.command.literals.iter().map(String::as_str).collect();
        if literals.as_slice() != ["justenoughbreeding", "taming"] {
            return Flow::Continue;
        }
        let kind = event
            .command
            .arguments
            .first()
            .and_then(|argument| match &argument.value {
                CommandArgumentValue::String(kind) => Some(kind.as_str()),
                _ => None,
            })
            .unwrap_or(RECIPE_TYPE);
        let (breeding, _) = parse_breeding_all(&host.recipes_of_type(BREEDING_TYPE));
        let cow = cow_food(host, &breeding);
        let summary = match kind {
            RECIPE_TYPE => {
                let (recipes, _) = parse_taming_all(&host.recipes_of_type(RECIPE_TYPE));
                runtime::summary(&recipes)
            }
            BREEDING_TYPE => runtime::summary_breeding(&breeding),
            _ => "recipes=0".to_owned(),
        };
        let refused = match kind {
            RECIPE_TYPE => parse_taming_all(&host.recipes_of_type(RECIPE_TYPE)).1,
            BREEDING_TYPE => parse_breeding_all(&host.recipes_of_type(BREEDING_TYPE)).1,
            _ => 0,
        };
        let panel = if kind == RECIPE_TYPE || kind == BREEDING_TYPE {
            let line = lock(&self.panel.line).clone();
            if line.is_empty() {
                "panel=none".to_owned()
            } else {
                line
            }
        } else {
            "panel=none".to_owned()
        };
        let _ = host.commands().feedback(Text::literal(format!(
            "justenoughbreeding taming type={kind} {summary} refused={refused} cow={cow} {panel}"
        )));
        Flow::Cancel
    }

    /// A click on one of this mod's panel tabs switches its active page.
    fn panel_event(&self, _host: &mut dyn ClientHost, event: &mut PanelEventEvent<'_>) {
        if event.mod_id != MOD_ID {
            return;
        }
        if let PanelEvent::Tab(index) = event.event
            && *index < TAB_COUNT as u32
        {
            *lock(&self.panel.active) = *index;
            lock(&self.panel.submitted).clear();
        }
    }

    /// While a container screen is open, show this mod's two-tab panel
    /// (upstream's categories beside the recipes), once per screen and state.
    fn client_tick_post(&self, host: &mut dyn ClientHost, _event: &mut ClientTickPostEvent) {
        let Some(screen) = host.current_screen() else {
            return;
        };
        // A container screen is one with a live menu; the creative screen has
        // none, the survival inventory has the player's.
        if host.screen_menu().is_none() {
            return;
        }
        let (taming, _) = parse_taming_all(&host.recipes_of_type(RECIPE_TYPE));
        let (breeding, _) = parse_breeding_all(&host.recipes_of_type(BREEDING_TYPE));
        if taming.is_empty() || breeding.is_empty() {
            return;
        }
        let taming: Vec<TamingRecipe> = taming
            .into_iter()
            .map(|recipe| with_spawn_egg(host, recipe))
            .collect();
        let breeding: Vec<BreedingRecipe> = breeding
            .into_iter()
            .map(|recipe| with_breeding_spawn_egg(host, recipe))
            .collect();
        let menu = screen.menu.as_deref().unwrap_or("");
        submit(&self.panel, host, &screen.id, menu, &taming, &breeding);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_readout_is_operator_only() {
        assert_eq!(COMMAND_LEVEL, 2);
        assert!(TAMING_COMMAND.starts_with("justenoughbreeding taming"));
    }

    #[test]
    fn the_panel_has_two_tabs_in_order() {
        assert_eq!(TAB_COUNT, 2);
        assert_eq!(
            runtime::panel_line(TAMING_TITLE, TAB_COUNT, 0, 3, Some("minecraft:cat")),
            "panel=Taming tabs=2 active=0 views=3 first=minecraft:cat"
        );
        assert_eq!(
            runtime::panel_line(
                BREEDING_TITLE,
                TAB_COUNT,
                1,
                26,
                Some("minecraft:armadillo")
            ),
            "panel=Breeding tabs=2 active=1 views=26 first=minecraft:armadillo"
        );
    }
}
