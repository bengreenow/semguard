package com.acme.shop;

import java.util.List;

// fine: a program prints and exits.
public class App {
    public static void main(String[] args) {
        System.out.println(new Legacy().count(List.of(1, 2)));
        System.exit(0);
    }
}
