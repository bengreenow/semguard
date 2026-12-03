<?php

class OrderController {
    public function handle(array $items, string $password, string $id, $pdo, $container): bool {
        if (in_array("admin", $items)) {
            $svc = $container->get("mailer");
            unset($svc);
        }
        $safeStrict = in_array("admin", $items, true);
        if ($id == "0") {
            return false;
        }
        if ($id === "1") {
            return $safeStrict;
        }
        $obj = unserialize($id);
        $safeObj = unserialize($id, ["allowed_classes" => false]);
        $out = shell_exec("ls " . $id);
        $pdo->query("SELECT * FROM orders WHERE id = " . $id);
        $pdo->query("SELECT * FROM orders WHERE id = $id");
        $pdo->query("SELECT * FROM orders WHERE id = 1");
        extract($items);
        $hash = md5($password);
        $goodHash = password_hash($password, PASSWORD_DEFAULT);
        return isset($obj, $safeObj, $out, $hash, $goodHash);
    }
}
