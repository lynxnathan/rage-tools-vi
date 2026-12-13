# Giving the hashes their names back

Names in this game are the case-insensitive **joaat** of the string — confirmed three ways: our
`handoff/names.tsv` (36,953 names), the community's shader preset table (`normal` → `0x4F485502`,
`standard` → `0xBCF03FC1`), and matches we found ourselves. So a hash is "unnamed" only while its
string is missing from the candidate pool, and `tools/name_recover.py` is the instrument that
searches a pool for it.

## Recovered so far (a hoodie's shader, `packs.rpf 0x7d41d010`)

| hash | name |
|---|---|
| `0xD5ED50F4` | the shader itself: `ped_standard_muv.sps` |
| `0xC6F46E79` | `speculartex` |
| `0x1E77BF4C` | `bumptex` |
| `0xB5FE3ACB` | `Fresnel` |
| `0xA98E2243` | `specularcolor` |

The texture parameters follow a `<stem>tex` convention (`speculartex`, `bumptex`), and the constant
ones are plain words (`Fresnel`, `specularcolor`). That convention is what makes brute force
tractable: a stem list plus a small suffix set names most of them.

## The pool, and what it takes to grow it

`name_recover.py` builds stems from `handoff/names.tsv`, the system word list and any extra lists
(`--add`), then tries each with `""`, `tex`, `sampler`, `map`, `texture`, `2`, `3`, `0`, `1`.

Pools tried and where they stand:

| pool | size | what it named |
|---|---|---|
| `names.tsv` + `/usr/share/dict/words` + tokens | 144,426 stems | `bumptex`, `Fresnel`, `speculartex` |
| the above + every ASCII string in `shaders.rpf` | 1,544,322 stems | nothing more |
| a curated RAGE vocabulary | +30 | `specularcolor` |

So the remaining hashes are not rare *English* words: they are game-specific names whose strings
live somewhere we have not mined yet. The next sources, in order of promise: the `.sps` preset
table's own parameter names (`common.rpf`), the meta field names, the script strings, and the
executable's string table.

## The pools are kept, not re-mined

`tools/mine_strings.py` harvests identifiers once and writes them gzipped:

```
handoff/names/executable.txt.gz      95,037   the game executable's ASCII identifiers
handoff/names/data-streams.txt.gz   183,923   identifiers inside data.rpf's inflated streams
```

`name_recover.py --add <files>` reads those (plain or `.gz`), so an attack is one command with a
451,000-stem pool. The remaining hoodie parameters are not in any of it: they are neither English
words nor strings carried in the executable or in `data.rpf`'s first 4,000 streams.

## A rule to keep

A name is only "recovered" when `joaat(name) == hash`. The tool reports nothing else, and no name is
ever assigned by guessing at the meaning of a hash.
