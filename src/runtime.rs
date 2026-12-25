//! The taming family's pure rules: parse the carried recipe JSON, order it,
//! plan the viewer page and summarise it for the readout command.
//!
//! No game access lives here; the glue in `lib.rs` resolves items and submits
//! the page through the host. JSON is read through the SDK's `serde_json`
//! re-export so the crate keeps one dependency.

use mod_api::serde_json::Value;

/// The mod id, the recipe namespace and the panel owner.
pub const MOD_ID: &str = "justenoughbreeding";

/// The recipe type the carried taming data names (`recipe/TamingRecipe.java`).
pub const RECIPE_TYPE: &str = "justenoughbreeding:taming";

/// The recipe type the carried breeding data names (`recipe/BreedingRecipe.java`).
pub const BREEDING_TYPE: &str = "justenoughbreeding:breeding";

/// The viewer page's title (`translation.justenoughbreeding.taming`).
pub const TAMING_TITLE: &str = "Taming";

/// The breeding viewer page's title (`translation.justenoughbreeding.breeding`).
pub const BREEDING_TITLE: &str = "Breeding";

/// One breeding recipe: a parent mob and the food that makes it breed
/// (`recipe/BreedingRecipe.java`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BreedingRecipe {
    /// The recipe id under `data/<namespace>/recipe/`.
    pub id: String,
    /// The file's `mod` field (the mod the mob belongs to).
    pub mod_id: String,
    /// The parent mob, an entity type id.
    pub entity: String,
    /// The breeding food / items.
    pub inputs: Vec<IngredientRef>,
    /// Extra items some mobs need beside the food.
    pub extra_inputs: Vec<IngredientRef>,
    /// The mob's spawn egg(s).
    pub spawn_eggs: Vec<IngredientRef>,
    /// Special outputs (frogspawn, sniffer egg, turtle egg).
    pub outputs: Vec<IngredientRef>,
    /// `input_entity_nbt` as JSON text, when the file restricts the mob's data.
    pub entity_nbt: Option<String>,
    /// Whether the parent mob must be tamed (`tamed`).
    pub tamed: bool,
}

/// What the viewer page shows for one breeding recipe.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BreedingView {
    /// The parent mob (the view's note line).
    pub entity: String,
    /// The breeding food, one cycling slot.
    pub inputs: Vec<IngredientRef>,
    /// Extra items, a second cycling slot.
    pub extra_inputs: Vec<IngredientRef>,
    /// Spawn eggs and special outputs, the result slots.
    pub results: Vec<IngredientRef>,
}

impl BreedingView {
    /// The short line under the recipe: the mob id.
    pub fn note(&self) -> &str {
        &self.entity
    }
}

/// Parse one breeding recipe file's JSON.
pub fn parse_breeding(id: &str, json: &Value) -> Result<BreedingRecipe, ParseError> {
    let object = json.as_object().ok_or(ParseError::NotObject)?;
    match object.get("type").and_then(Value::as_str) {
        Some(BREEDING_TYPE) => {}
        Some(other) => return Err(ParseError::WrongType(other.to_owned())),
        None => return Err(ParseError::WrongType(String::new())),
    }
    let entity = object
        .get("input_entity")
        .and_then(Value::as_str)
        .ok_or(ParseError::MissingEntity)?
        .to_owned();
    let mod_id = object
        .get("mod")
        .and_then(Value::as_str)
        .ok_or(ParseError::MissingMod)?
        .to_owned();
    Ok(BreedingRecipe {
        id: id.to_owned(),
        mod_id,
        entity,
        inputs: ingredients(object.get("inputs"), "inputs")?,
        extra_inputs: ingredients(object.get("extra_inputs"), "extra_inputs")?,
        spawn_eggs: ingredients(object.get("spawn_eggs"), "spawn_eggs")?,
        outputs: ingredients(object.get("outputs"), "outputs")?,
        entity_nbt: object.get("input_entity_nbt").map(Value::to_string),
        tamed: object
            .get("tamed")
            .and_then(Value::as_bool)
            .unwrap_or(false),
    })
}

/// Order breeding recipes by mob, then recipe id.
pub fn sort_breeding(recipes: &mut [BreedingRecipe]) {
    recipes.sort_by(|a, b| a.entity.cmp(&b.entity).then_with(|| a.id.cmp(&b.id)));
}

/// The page entry for one breeding recipe: spawn eggs, then special outputs.
pub fn breeding_view(recipe: &BreedingRecipe) -> BreedingView {
    let mut results = recipe.spawn_eggs.clone();
    for output in &recipe.outputs {
        if !results.contains(output) {
            results.push(output.clone());
        }
    }
    BreedingView {
        entity: recipe.entity.clone(),
        inputs: recipe.inputs.clone(),
        extra_inputs: recipe.extra_inputs.clone(),
        results,
    }
}

/// The breeding tab icon: first spawn egg, else first output, else first food.
pub fn breeding_tab_icon(recipes: &[BreedingRecipe]) -> Option<IngredientRef> {
    recipes
        .iter()
        .find_map(|recipe| recipe.spawn_eggs.first().cloned())
        .or_else(|| {
            recipes
                .iter()
                .find_map(|recipe| recipe.outputs.first().cloned())
        })
        .or_else(|| {
            recipes
                .first()
                .and_then(|recipe| recipe.inputs.first().cloned())
        })
}

/// The breeding food of `minecraft:cow`, as written in the recipe file.
pub fn cow_food_ref(recipes: &[BreedingRecipe]) -> Option<IngredientRef> {
    recipes
        .iter()
        .find(|recipe| recipe.entity == "minecraft:cow")
        .and_then(|recipe| recipe.inputs.first().cloned())
}

/// A stable one-line summary of the parsed breeding page.
pub fn summary_breeding(recipes: &[BreedingRecipe]) -> String {
    let first = recipes
        .first()
        .map(|recipe| recipe.entity.as_str())
        .unwrap_or("none");
    format!("recipes={} first={first}", recipes.len())
}

/// One ingredient as the recipe file writes it: an item id or a tag id.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum IngredientRef {
    Item(String),
    Tag(String),
}

impl IngredientRef {
    /// The id as written (`minecraft:bone`, `minecraft:fishes`).
    pub fn value(&self) -> &str {
        match self {
            Self::Item(id) | Self::Tag(id) => id,
        }
    }

    /// The ingredient as a recipe-file ingredient string, for `Host::recipe_ingredient`:
    /// a JSON string item (`"minecraft:bone"`) or a `#tag` (`"#minecraft:cow_food"`).
    /// The host wrapper accepts only a string, an array of strings or a `#tag`, never
    /// the object form upstream files use, so the object is translated here.
    pub fn json(&self) -> String {
        match self {
            Self::Item(id) => format!("\"{id}\""),
            Self::Tag(id) => format!("\"#{id}\""),
        }
    }
}

/// One taming recipe: a parent mob and the items that tame it
/// (`recipe/TamingRecipe.java`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TamingRecipe {
    /// The recipe id under `data/<namespace>/recipe/`.
    pub id: String,
    /// The file's `mod` field (the mod the mob belongs to).
    pub mod_id: String,
    /// The parent mob, an entity type id.
    pub entity: String,
    /// The taming items.
    pub inputs: Vec<IngredientRef>,
    /// Extra items some mobs want beside the taming item.
    pub extra_inputs: Vec<IngredientRef>,
    /// The mob's spawn egg(s): the file's, or the entity's own resolved by the glue.
    pub spawn_eggs: Vec<IngredientRef>,
    /// `input_entity_nbt` as JSON text, when the file restricts the mob's data.
    pub entity_nbt: Option<String>,
}

/// Why a taming recipe file was refused; it is then skipped, as the game
/// skips a recipe it cannot parse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseError {
    /// The recipe JSON is not an object.
    NotObject,
    /// The `type` is not `justenoughbreeding:taming`.
    WrongType(String),
    /// No string `input_entity`.
    MissingEntity,
    /// No string `mod`.
    MissingMod,
    /// An ingredient entry is neither `{"item": …}` nor `{"tag": …}`.
    BadIngredient(String),
}

impl std::fmt::Display for ParseError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotObject => write!(f, "recipe is not a JSON object"),
            Self::WrongType(kind) => write!(f, "type {kind:?} is not {RECIPE_TYPE}"),
            Self::MissingEntity => write!(f, "missing string input_entity"),
            Self::MissingMod => write!(f, "missing string mod"),
            Self::BadIngredient(field) => write!(f, "bad ingredient in {field}"),
        }
    }
}

/// What the viewer page shows for one recipe: the mob line and its slots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TamingView {
    /// The parent mob (the view's note line).
    pub entity: String,
    /// The taming items, one cycling slot.
    pub inputs: Vec<IngredientRef>,
    /// Extra items, a second cycling slot.
    pub extra_inputs: Vec<IngredientRef>,
    /// Spawn eggs, the result slots.
    pub results: Vec<IngredientRef>,
}

impl TamingView {
    /// The short line under the recipe: the mob id.
    pub fn note(&self) -> &str {
        &self.entity
    }
}

/// Parse one recipe file's JSON.
pub fn parse_taming(id: &str, json: &Value) -> Result<TamingRecipe, ParseError> {
    let object = json.as_object().ok_or(ParseError::NotObject)?;
    match object.get("type").and_then(Value::as_str) {
        Some(RECIPE_TYPE) => {}
        Some(other) => return Err(ParseError::WrongType(other.to_owned())),
        None => return Err(ParseError::WrongType(String::new())),
    }
    let entity = object
        .get("input_entity")
        .and_then(Value::as_str)
        .ok_or(ParseError::MissingEntity)?
        .to_owned();
    let mod_id = object
        .get("mod")
        .and_then(Value::as_str)
        .ok_or(ParseError::MissingMod)?
        .to_owned();
    Ok(TamingRecipe {
        id: id.to_owned(),
        mod_id,
        entity,
        inputs: ingredients(object.get("inputs"), "inputs")?,
        extra_inputs: ingredients(object.get("extra_inputs"), "extra_inputs")?,
        spawn_eggs: ingredients(object.get("spawn_eggs"), "spawn_eggs")?,
        entity_nbt: object.get("input_entity_nbt").map(Value::to_string),
    })
}

/// One ingredient field: absent is empty, an array is a list, one object is a
/// list of one (NeoForge's `Ingredient.CODEC` accepts both).
fn ingredients(value: Option<&Value>, field: &str) -> Result<Vec<IngredientRef>, ParseError> {
    let Some(value) = value else {
        return Ok(Vec::new());
    };
    let entries: Vec<&Value> = match value {
        Value::Array(list) => list.iter().collect(),
        single => vec![single],
    };
    entries
        .into_iter()
        .map(|entry| ingredient(entry, field))
        .collect()
}

fn ingredient(value: &Value, field: &str) -> Result<IngredientRef, ParseError> {
    match value {
        Value::Object(object) => {
            if let Some(item) = object.get("item").and_then(Value::as_str) {
                return Ok(IngredientRef::Item(item.to_owned()));
            }
            if let Some(tag) = object.get("tag").and_then(Value::as_str) {
                return Ok(IngredientRef::Tag(tag.to_owned()));
            }
            Err(ParseError::BadIngredient(field.to_owned()))
        }
        Value::String(id) => match id.strip_prefix('#') {
            Some(tag) => Ok(IngredientRef::Tag(tag.to_owned())),
            None => Ok(IngredientRef::Item(id.clone())),
        },
        _ => Err(ParseError::BadIngredient(field.to_owned())),
    }
}

/// Order recipes by mob, then recipe id, so a page is stable across reloads.
pub fn sort_recipes(recipes: &mut [TamingRecipe]) {
    recipes.sort_by(|a, b| a.entity.cmp(&b.entity).then_with(|| a.id.cmp(&b.id)));
}

/// The page entry for one recipe.
pub fn view(recipe: &TamingRecipe) -> TamingView {
    TamingView {
        entity: recipe.entity.clone(),
        inputs: recipe.inputs.clone(),
        extra_inputs: recipe.extra_inputs.clone(),
        results: recipe.spawn_eggs.clone(),
    }
}

/// The tab icon: the first spawn egg any recipe carries, else the first input.
pub fn tab_icon(recipes: &[TamingRecipe]) -> Option<IngredientRef> {
    recipes
        .iter()
        .find_map(|recipe| recipe.spawn_eggs.first().cloned())
        .or_else(|| {
            recipes
                .first()
                .and_then(|recipe| recipe.inputs.first().cloned())
        })
}

/// The taming items of one recipe, `|`-joined (`minecraft:cod|minecraft:salmon`).
pub fn input_list(recipe: &TamingRecipe) -> String {
    recipe
        .inputs
        .iter()
        .map(IngredientRef::value)
        .collect::<Vec<_>>()
        .join("|")
}

/// The mob id without its `minecraft:` prefix (`wolf`, `alexsmobs:crow`).
pub fn short_entity(id: &str) -> &str {
    id.strip_prefix("minecraft:").unwrap_or(id)
}

/// A stable one-line summary of the parsed page, parsed by the harness:
/// `recipes=3 entities=cat,parrot,wolf inputs=cat=2,parrot=6,wolf=1 wolf=minecraft:bone`.
pub fn summary(recipes: &[TamingRecipe]) -> String {
    let entities = recipes
        .iter()
        .map(|recipe| short_entity(&recipe.entity))
        .collect::<Vec<_>>()
        .join(",");
    let inputs = recipes
        .iter()
        .map(|recipe| format!("{}={}", short_entity(&recipe.entity), recipe.inputs.len()))
        .collect::<Vec<_>>()
        .join(",");
    let wolf = recipes
        .iter()
        .find(|recipe| recipe.entity == "minecraft:wolf")
        .map(input_list)
        .unwrap_or_default();
    format!(
        "recipes={} entities={entities} inputs={inputs} wolf={wolf}",
        recipes.len()
    )
}

/// The page line the readout reports: `panel=none` until the page is
/// submitted, then `panel=Taming tabs=2 active=0 views=3 first=minecraft:cat`
/// or `panel=Breeding tabs=2 active=1 views=26 first=minecraft:armadillo`.
pub fn panel_line(
    title: &str,
    tab_count: usize,
    active: u32,
    views_len: usize,
    first: Option<&str>,
) -> String {
    match first {
        None => "panel=none".to_owned(),
        Some(first) => format!(
            "panel={title} tabs={tab_count} active={active} views={views_len} first={first}"
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mod_api::serde_json::json;

    fn wolf() -> Value {
        json!({
            "type": "justenoughbreeding:taming",
            "mod": "minecraft",
            "input_entity": "minecraft:wolf",
            "inputs": [{"item": "minecraft:bone"}]
        })
    }

    #[test]
    fn parses_one_mob_and_its_item() {
        let recipe = parse_taming("justenoughbreeding:taming/minecraft/wolf", &wolf()).unwrap();
        assert_eq!(recipe.entity, "minecraft:wolf");
        assert_eq!(recipe.mod_id, "minecraft");
        assert_eq!(
            recipe.inputs,
            vec![IngredientRef::Item("minecraft:bone".into())]
        );
        assert!(recipe.extra_inputs.is_empty());
        assert!(recipe.spawn_eggs.is_empty());
        assert_eq!(recipe.entity_nbt, None);
    }

    #[test]
    fn keeps_every_input_in_file_order() {
        let cat = json!({
            "type": "justenoughbreeding:taming",
            "mod": "minecraft",
            "input_entity": "minecraft:cat",
            "inputs": [{"item": "minecraft:cod"}, {"item": "minecraft:salmon"}]
        });
        let recipe = parse_taming("justenoughbreeding:taming/minecraft/cat", &cat).unwrap();
        assert_eq!(
            recipe.inputs,
            vec![
                IngredientRef::Item("minecraft:cod".into()),
                IngredientRef::Item("minecraft:salmon".into())
            ]
        );
    }

    #[test]
    fn reads_tags_extra_inputs_and_spawn_eggs() {
        let file = json!({
            "type": "justenoughbreeding:taming",
            "mod": "alexsmobs",
            "input_entity": "alexsmobs:crow",
            "inputs": [{"tag": "alexsmobs:crow_tameables"}],
            "extra_inputs": [{"item": "minecraft:gold_nugget"}],
            "spawn_eggs": [{"item": "alexsmobs:spawn_egg_crow"}],
            "input_entity_nbt": {"variant": 2}
        });
        let recipe = parse_taming("justenoughbreeding:taming/alexsmobs/crow", &file).unwrap();
        assert_eq!(
            recipe.inputs,
            vec![IngredientRef::Tag("alexsmobs:crow_tameables".into())]
        );
        assert_eq!(
            recipe.extra_inputs,
            vec![IngredientRef::Item("minecraft:gold_nugget".into())]
        );
        assert_eq!(
            recipe.spawn_eggs,
            vec![IngredientRef::Item("alexsmobs:spawn_egg_crow".into())]
        );
        assert_eq!(recipe.entity_nbt.as_deref(), Some("{\"variant\":2}"));
    }

    #[test]
    fn a_single_ingredient_object_is_accepted_as_a_list() {
        let file = json!({
            "type": "justenoughbreeding:taming",
            "mod": "minecraft",
            "input_entity": "minecraft:wolf",
            "inputs": {"item": "minecraft:bone"}
        });
        assert_eq!(
            parse_taming("x", &file).unwrap().inputs,
            vec![IngredientRef::Item("minecraft:bone".into())]
        );
    }

    #[test]
    fn refuses_a_foreign_type() {
        let mut file = wolf();
        file["type"] = json!("minecraft:crafting_shapeless");
        assert_eq!(
            parse_taming("x", &file),
            Err(ParseError::WrongType("minecraft:crafting_shapeless".into()))
        );
    }

    #[test]
    fn refuses_a_missing_mob() {
        let mut file = wolf();
        file.as_object_mut().unwrap().remove("input_entity");
        assert_eq!(parse_taming("x", &file), Err(ParseError::MissingEntity));
    }

    #[test]
    fn refuses_a_missing_mod() {
        let mut file = wolf();
        file.as_object_mut().unwrap().remove("mod");
        assert_eq!(parse_taming("x", &file), Err(ParseError::MissingMod));
    }

    #[test]
    fn refuses_a_non_object_recipe() {
        assert_eq!(parse_taming("x", &json!([1])), Err(ParseError::NotObject));
    }

    #[test]
    fn refuses_a_malformed_ingredient() {
        let mut file = wolf();
        file["inputs"] = json!([42]);
        assert_eq!(
            parse_taming("x", &file),
            Err(ParseError::BadIngredient("inputs".into()))
        );
    }

    #[test]
    fn ingredient_json_uses_the_host_string_forms() {
        assert_eq!(
            IngredientRef::Item("minecraft:bone".into()).json(),
            "\"minecraft:bone\""
        );
        assert_eq!(
            IngredientRef::Tag("minecraft:cow_food".into()).json(),
            "\"#minecraft:cow_food\""
        );
    }

    #[test]
    fn reads_hash_prefixed_tag_strings() {
        let file = json!({
            "type": "justenoughbreeding:taming",
            "mod": "minecraft",
            "input_entity": "minecraft:cat",
            "inputs": ["#minecraft:cat_food", "minecraft:cod"]
        });
        let recipe = parse_taming("x", &file).unwrap();
        assert_eq!(
            recipe.inputs,
            vec![
                IngredientRef::Tag("minecraft:cat_food".into()),
                IngredientRef::Item("minecraft:cod".into())
            ]
        );
    }

    fn recipe(entity: &str, id: &str, input: &str) -> TamingRecipe {
        TamingRecipe {
            id: id.into(),
            mod_id: "minecraft".into(),
            entity: entity.into(),
            inputs: vec![IngredientRef::Item(input.into())],
            extra_inputs: Vec::new(),
            spawn_eggs: Vec::new(),
            entity_nbt: None,
        }
    }

    #[test]
    fn sorts_by_mob_then_id() {
        let mut recipes = vec![
            recipe("minecraft:wolf", "b", "minecraft:bone"),
            recipe("minecraft:cat", "a", "minecraft:cod"),
            recipe("minecraft:wolf", "a", "minecraft:bone"),
        ];
        sort_recipes(&mut recipes);
        let order: Vec<&str> = recipes.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(order, ["a", "a", "b"]);
        assert_eq!(recipes[0].entity, "minecraft:cat");
        assert_eq!(recipes[1].entity, "minecraft:wolf");
        assert_eq!(recipes[2].entity, "minecraft:wolf");
    }

    #[test]
    fn a_view_carries_the_mob_and_slots() {
        let mut r = recipe("minecraft:wolf", "x", "minecraft:bone");
        r.spawn_eggs = vec![IngredientRef::Item("minecraft:wolf_spawn_egg".into())];
        let view = view(&r);
        assert_eq!(view.entity, "minecraft:wolf");
        assert_eq!(view.note(), "minecraft:wolf");
        assert_eq!(view.inputs, r.inputs);
        assert_eq!(view.results, r.spawn_eggs);
    }

    #[test]
    fn the_tab_prefers_a_spawn_egg_then_the_first_input() {
        let plain = vec![recipe("minecraft:wolf", "x", "minecraft:bone")];
        assert_eq!(
            tab_icon(&plain),
            Some(IngredientRef::Item("minecraft:bone".into()))
        );
        let mut egged = plain.clone();
        egged[0].spawn_eggs = vec![IngredientRef::Item("minecraft:wolf_spawn_egg".into())];
        assert_eq!(
            tab_icon(&egged),
            Some(IngredientRef::Item("minecraft:wolf_spawn_egg".into()))
        );
        assert_eq!(tab_icon(&[]), None);
    }

    #[test]
    fn input_list_joins_the_items() {
        let mut r = recipe("minecraft:cat", "x", "minecraft:cod");
        r.inputs
            .push(IngredientRef::Item("minecraft:salmon".into()));
        assert_eq!(input_list(&r), "minecraft:cod|minecraft:salmon");
    }

    #[test]
    fn the_summary_is_stable_and_parseable() {
        let recipes = vec![
            recipe("minecraft:cat", "a", "minecraft:cod"),
            recipe("minecraft:wolf", "b", "minecraft:bone"),
        ];
        let line = summary(&recipes);
        assert_eq!(
            line,
            "recipes=2 entities=cat,wolf inputs=cat=1,wolf=1 wolf=minecraft:bone"
        );
    }

    #[test]
    fn the_panel_line_names_the_submitted_page_and_active_tab() {
        assert_eq!(panel_line(TAMING_TITLE, 2, 0, 0, None), "panel=none");
        assert_eq!(
            panel_line(TAMING_TITLE, 2, 0, 1, Some("minecraft:cat")),
            "panel=Taming tabs=2 active=0 views=1 first=minecraft:cat"
        );
        assert_eq!(
            panel_line(BREEDING_TITLE, 2, 1, 26, Some("minecraft:armadillo")),
            "panel=Breeding tabs=2 active=1 views=26 first=minecraft:armadillo"
        );
    }

    fn breeding(entity: &str, id: &str, tag: &str) -> BreedingRecipe {
        BreedingRecipe {
            id: id.into(),
            mod_id: "minecraft".into(),
            entity: entity.into(),
            inputs: vec![IngredientRef::Tag(tag.into())],
            extra_inputs: Vec::new(),
            spawn_eggs: Vec::new(),
            outputs: Vec::new(),
            entity_nbt: None,
            tamed: false,
        }
    }

    #[test]
    fn parses_breeding_food_tamed_nbt_and_outputs() {
        let file = json!({
            "type": "justenoughbreeding:breeding",
            "mod": "minecraft",
            "input_entity": "minecraft:cow",
            "inputs": [{"tag": "minecraft:cow_food"}],
            "tamed": true,
            "input_entity_nbt": {"Type": "brown"}
        });
        let parsed = parse_breeding("justenoughbreeding:breeding/minecraft/cow", &file).unwrap();
        assert_eq!(parsed.entity, "minecraft:cow");
        assert_eq!(parsed.mod_id, "minecraft");
        assert_eq!(
            parsed.inputs,
            vec![IngredientRef::Tag("minecraft:cow_food".into())]
        );
        assert!(parsed.tamed);
        assert_eq!(parsed.entity_nbt.as_deref(), Some("{\"Type\":\"brown\"}"));

        let frog = json!({
            "type": "justenoughbreeding:breeding",
            "mod": "minecraft",
            "input_entity": "minecraft:frog",
            "inputs": [{"tag": "minecraft:frog_food"}],
            "outputs": [{"item": "minecraft:frogspawn"}]
        });
        let parsed = parse_breeding("x", &frog).unwrap();
        assert!(!parsed.tamed);
        assert_eq!(
            parsed.outputs,
            vec![IngredientRef::Item("minecraft:frogspawn".into())]
        );
    }

    #[test]
    fn refuses_non_breeding_type_and_missing_fields() {
        let mut file = json!({
            "type": "justenoughbreeding:breeding",
            "mod": "minecraft",
            "input_entity": "minecraft:cow",
            "inputs": [{"tag": "minecraft:cow_food"}]
        });
        assert_eq!(parse_breeding("x", &json!([1])), Err(ParseError::NotObject));
        file["type"] = json!("justenoughbreeding:taming");
        assert_eq!(
            parse_breeding("x", &file),
            Err(ParseError::WrongType("justenoughbreeding:taming".into()))
        );
        file["type"] = json!("justenoughbreeding:breeding");
        file.as_object_mut().unwrap().remove("input_entity");
        assert_eq!(parse_breeding("x", &file), Err(ParseError::MissingEntity));
    }

    #[test]
    fn breeding_tab_prefers_spawn_egg_then_output_then_food() {
        let mut recipes = vec![breeding("minecraft:cow", "a", "minecraft:cow_food")];
        assert_eq!(
            breeding_tab_icon(&recipes),
            Some(IngredientRef::Tag("minecraft:cow_food".into()))
        );
        recipes[0]
            .outputs
            .push(IngredientRef::Item("minecraft:frogspawn".into()));
        assert_eq!(
            breeding_tab_icon(&recipes),
            Some(IngredientRef::Item("minecraft:frogspawn".into()))
        );
        recipes[0]
            .spawn_eggs
            .push(IngredientRef::Item("minecraft:cow_spawn_egg".into()));
        assert_eq!(
            breeding_tab_icon(&recipes),
            Some(IngredientRef::Item("minecraft:cow_spawn_egg".into()))
        );
        assert_eq!(breeding_tab_icon(&[]), None);
    }

    #[test]
    fn cow_food_and_breeding_summary_are_stable() {
        let mut recipes = vec![
            breeding("minecraft:cow", "b", "minecraft:cow_food"),
            breeding("minecraft:armadillo", "a", "minecraft:armadillo_food"),
        ];
        sort_breeding(&mut recipes);
        assert_eq!(recipes[0].entity, "minecraft:armadillo");
        assert_eq!(
            cow_food_ref(&recipes),
            Some(IngredientRef::Tag("minecraft:cow_food".into()))
        );
        assert_eq!(
            summary_breeding(&recipes),
            "recipes=2 first=minecraft:armadillo"
        );
        let view = breeding_view(&recipes[1]);
        assert_eq!(view.note(), "minecraft:cow");
        assert_eq!(view.inputs, recipes[1].inputs);
    }
}
