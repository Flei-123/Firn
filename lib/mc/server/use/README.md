# use
Right click with an item. `use_item.fi` handles the packet and asks each item module in turn; `use_hand.fi` knows the hand, its aim and how a used
item leaves it; `use_bucket.fi` fills and empties buckets. A new usable item gets its own `use_*.fi` and one line in `use_item.use_stack`.
