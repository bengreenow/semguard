HandleDamage(Items : []int) : void =
    if (First := Items[0]):
        DoWork(First)

HandleWithElse(Items : []int) : void =
    if (First := Items[0]):
        DoWork(First)
    else:
        DoFallback()
