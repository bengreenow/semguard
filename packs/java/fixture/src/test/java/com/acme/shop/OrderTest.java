package com.acme.shop;

import java.util.ArrayList;

class OrderTest {
    void saves() throws Exception {
        Thread.sleep(10);
        new Order(new ArrayList<>()).save();
        System.out.println("fine: a test prints");
    }
}
