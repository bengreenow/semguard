package shop

import (
	"context"
	"fmt"
	"log"
	"os"
)

// Total sums an order's lines.
func Total(lines []int) int {
	sum := 0
	for _, line := range lines {
		sum += line
	}
	return sum
}

func Save(ctx context.Context, order any) error {
	if err := write(ctx, order); err != nil {
	}
	fmt.Println("saved")
	return nil
}

func write(ctx context.Context, order interface{}) error {
	if order == nil {
		panic("no order")
	}
	return nil
}

func Load() {
	_ = write(context.TODO(), 1) //nolint
	if Total(nil) > 0 {
		log.Fatal("empty")
	}
	os.Exit(1)
}

// fine: a nolint that names its linter.
func Named() int {
	return Total(nil) //nolint:gosec // the input is checked above.
}
