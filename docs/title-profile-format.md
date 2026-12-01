# Title profiles

The engine is generic: a translator of console and system interfaces. What it knows of one title (where to patch its executable, which of its shaders play which role for the engine, and data tables) lives in a **title profile**, a file kept outside this repository. The engine reads one at start if one is there; without one, it runs the title as generically as it can, and every feature that needs the profile is off (said once in the log).

This repository holds the engine side only: the reader (`crates/victory-profile`), the roles it knows, the refusal rules, and tests with a made-up executable. It holds no profile of any real title.

## Where a profile is looked for

In order, the first that has a `profile.toml` for this executable:

1. the folder named by `VICTORY_TITLE_PROFILE_DIR`;
2. the folder of the title's executable;
3. `%LOCALAPPDATA%\foxhound\profiles\<hash>`, where `<hash>` is the BLAKE3 hash of the executable's file in hex.

A profile found for another executable is passed by, with a line. The launcher will get a **Load title profile…** button that copies a chosen `profile.toml` and the table files beside it into the third place, so a player does not have to find the folder.

## The file

`profile.toml`, plain text, with binary tables beside it:

```toml
format = 1

[image]
blake3 = "…64 hex digits…"     # the executable's file

[[patch]]
group = "some_group"            # applied all or nothing
offset = 0x1234                 # in the executable's image, as loaded
stock_blake3 = "…64 hex…"       # BLAKE3 of the bytes there now, as many as `replace` has
replace = "9090"                # the bytes written instead, in hex

[[shader]]
role = "bake"                   # what the engine does with it
hash = "0123456789abcdef"       # the engine's 16-hex id of the program
# or, for shaders known by name:
# name_len = 24
# name_fnv = "…16 hex…"         # FNV-1a 64 of the name

# or by the 16-byte digest the shader's container carries:
# digest = "…32 hex…"

[[code_patch]]                  # a patch of a shader's own code before translation
role = "tiled_light_writers"
digest = "…32 hex…"             # or hash = "…16 hex…"
offset = 0x40                   # in the program
expect = "…hex…"                # the bytes there; a shader that differs is left alone
replace = "…hex…"               # as many bytes as `expect`

[[table]]
name = "bcpack"
file = "bcpack-tables.dat"     # beside profile.toml
blake3 = "…64 hex…"
```

Unknown keys refuse the file (a misspelling is not silently ignored).

## Roles

A role names what the engine does with a shader, never what the title calls it:

| Role | The engine… |
|---|---|
| `bake` | uploads the textures it picks by index before it draws |
| `bake_geometry` | treats it as the geometry stage of a bake |
| `interface_composite` | takes the picture before it as the scene without the interface (frame generation) |
| `scene_kernel_64` | runs it 64 lanes wide |
| `leave_out` | does not run it by default (`VICTORY_LEAVE_OUT` adds hashes) |
| `early_pipeline` | makes its pipeline early |
| `face_shapes` | gives it the blend-shape map made at creation |
| `ambient.*` | uses it for the stand-in for indirect light (each sub-role one input) |
| `water.*` | applies the water fixes to it; `water.leave_out`: does not run it with `VICTORY_WATER_LEAVE_OUT=1` (the launcher's water setting "nopatches") |
| `pass.*` | counts it in the culling census under that number (`pass.0` to `pass.8`) |

The translator's roles (`scene_kernel_64`, `wave_wide`, `wave_wide_refused`, `tile_list_append`, `tiled_light_writers`, `tile_list_local_plain`, `shadow_rays`) and code patches decide how shaders are translated: the profile's translation key (a digest of those alone, with the format number) is part of the shader cache's key, so a profile that changes a translation translates anew, and one that changes only other roles does not. The run and the shader commands (`victory shaders`, `victory warm`) read the same profile in the same way.

Other roles: `scene_input` (pipelines made at creation), `rt_resolve` and `probe_ray_activation` (left out of cold pipeline making), `cull_census` (a diagnostic count).

A role the engine does not know is left out with a line, not an error.

## Refusals

- **Another executable:** the whole profile is refused.
- **Another format number:** the whole profile is refused (read before the rest, so a newer format with new keys is said as such).
- **Patch sites that overlap**, in one group or in two: the whole profile is refused.
- **A table file that is not a plain name** beside the profile (a folder, a drive, a stream): the whole profile is refused.
- **A patch group whose stock bytes differ** at any of its sites (or cannot be read): the group is skipped whole; nothing of it is written. Other groups are checked on their own.
- **A table whose file is missing or hashes otherwise:** refused; the feature that needs it is off.
- **A malformed entry:** the whole profile is refused, with the entry named.

Every line says file names and hashes, never title words.

## Making a profile

A profile is made by whoever has the knowledge of a title, from the values that title needs. It is not part of this repository, and none is distributed from here.
