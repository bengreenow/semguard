<?php
namespace App\Shop;

class OrderService {
    public function process(string $raw, array $items): int {
        // Previously, this returned a string.
        global $db;
        $val = @file_get_contents($raw);
        eval('$x = 1;');
        var_dump($val);

        try {
            $count = count($items);
        } catch (\RuntimeException $e) {
        }

        if ($count < 0) {
            goto done;
        }

        done:
        if ($count === 0) {
            exit(1);
        }

        return $this->deep($items);
    }

    public function deep(array $items): int {
        if (count($items) > 0) {
            foreach ($items as $item) {
                if ($item > 0) {
                    while ($item > 1) {
                        if ($item === 2) {
                            return 2;
                        }
                        $item--;
                    }
                }
            }
        }
        return 0;
    }

    public function clean(int $x): int {
        try {
            return $x + 1;
        } catch (\RuntimeException $e) {
            throw $e;
        }
    }
}
