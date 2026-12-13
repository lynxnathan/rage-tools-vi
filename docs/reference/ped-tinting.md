# Ped clothing tinting: the albedo is a mask, not a colour

Measured 2026-12-13. The law below is the community's, read out of their code and issue discussions;
the *verification* against our own bytes is ours, and it is the reason this page exists: it closes the
"which channel order is the albedo" question properly rather than by opinion.

## The law

For `ped_standard*` and non-preset `ped_standard_muv*` garments, the `diffusetex` slot is a **tint
mask**, and the colour the game draws is computed per texel against a **tint palette** held in the
wardrobe / appearance data:

```
col = palette[G][r0]                        # the row the green channel selects
col = lerp(col, palette[G][r1], R)          # the red channel blends toward a second row
col = lerp(col, palette[G][r2], B)          # the blue channel blends toward a third
```

So `G` is a **palette row index**, `R` and `B` are **blend weights** between three rows — not colour
channels at all. The three rows `r0`, `r1`, `r2` come from the item's wardrobe entry; the palette
itself (`rows × colours`) comes with it.

Source: SixNG `pedtint::bake_tint_3row` (PR #814, "3-row direct-UV palette tinting … matching
`PS_DeferredPedTexturedNC`"), with the palette rows resolved from the wardrobe (`clothskin`, PR #812,
scanning `packs.rpf`'s wardrobe PSO catalogue and `0x7a` items for `Albedo`, `Normal`, `Material`,
`GarmentPreset`, flat colours and **tint palettes**).

## Verified on our own texture

The hoodie's `diffusetex` (key `0xAD0216AE93DAEEB6`, 1024² BC7):

| channel | behaviour | what it means |
|---|---|---|
| `G` | 71.8 % of pixels at 127–129, remainder in scattered values | a *row index*, neutral (≈0.5) over most of the fabric |
| `R` | 107 … 211, smooth | a blend weight |
| `B` | 0 … 189, smooth | a blend weight |

A colour texture does not look like that: three independent, wide channels. This one has a tensor-like
channel that sits at a constant and two that vary — exactly what a two-weight, one-index mask is.

It also explains the two things that looked wrong before:

* **the hue we were seeing was the mask itself** — teal, olive or anything else was a property of how
  our viewer displayed a mask, never of the garment;
* **red↔blue "channel order"** changes the mask's two *weights*, so one of the two orders looks like a
  plausible fabric and the other like its negative. Neither is "the colour".

## What is still missing

The palette. It is not in the material — `tintpaletteselector` is a constant-buffer parameter whose
buffer is empty on this asset, so the selection and the rows both live in the **wardrobe / appearance
data**. Three steps from here:

1. find the wardrobe resource that names this drawable (the community's `clothskin` index does it by
   scanning `packs.rpf`'s wardrobe PSO catalogue and `0x7a` items);
2. read its tint palette (rows × colours) and the three row indices per item;
3. bake `col = palette[G][r0] → lerp by R → lerp by B` per texel, and the viewer shows the garment as
   the game does.

The body-shape deformation the operator pointed at is separate and comes after: the same UVs move with
the wearer, so a garment's fit is a function of the character, not of the texture.
