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
