# Just Enough Breeding (Horizon port, slice 1)

A clean-room Rust port of Just Enough Breeding 3.3.1
(Christofmeg/JustEnoughBreeding, MIT) to Horizon 26.3 at pin `7ec3f5b`.

Upstream is a JEI/REI/EMI plugin that displays breeding information. The
Horizon SDK has no JEI plugin surface (re-derived at `7ec3f5b`: every JEI/REI/
EMI plugin symbol is absent), so this slice maps the smallest family, **taming**
(one parent mob plus the items that tame it), onto Horizon's own recipe viewer:

- the `justenoughbreeding:taming` recipe type and its object-preserving
  serializer;
- the vanilla taming recipes carried as data (wolf ← bone, cat ← cod or
  salmon, parrot ← six seeds);
- a **Taming** page submitted through `panel_recipes` while a container
  screen is open, one recipe view per mob (the taming items cycling in a slot,
  the mob's spawn egg as the result, the mob id as the note line);
- a readout (harness aid, not upstream): `/justenoughbreeding taming [type]`
  reports the parsed page.

Not yet ported: the breeding, temper, transformation, trusting and allay
duplication families, the extra-input slot, the mob render, the config/GUI,
and the JEI/REI/EMI plugin classes themselves. The 314 taming data files that
name mods absent from Horizon are not carried. See `notes.md` for the gate
record, coverage table, deviations and evidence.

Licence: MIT (see `LICENSE`).
