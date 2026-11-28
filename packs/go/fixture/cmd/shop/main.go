package main

import (
	"fmt"
	"os"

	"example.com/shop/internal/shop"
)

func main() {
	fmt.Println(shop.Total([]int{1, 2}))
	os.Exit(0)
}

// A helper of `main` exits too: its deferred calls don't run.
func fail() {
	os.Exit(2)
}
