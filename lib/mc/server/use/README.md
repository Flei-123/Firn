# use
Right click with an item. `use_item.fi` handles the packet and asks each item module in turn; `use_hand.fi` knows the hand, its aim and how a used
item leaves it; `use_bucket.fi` fills and empties buckets, `use_bow.fi` draws and looses the
bow (release comes from `play/play_dig.fi`), `use_throw.fi` throws snowballs and eggs,
`use_firework.fi` sets off rockets (on a block face, or as the push of a glide),
`use_crossbow.fi` loads and shoots the crossbow, `use_trident.fi` throws the trident or starts `riptide.fi`; `ammo.fi` picks the
arrows, `use_release.fi` hands the let-go button to whoever was drawing. A new usable item gets its own `use_*.fi` and one line in `use_item.use_stack`.
