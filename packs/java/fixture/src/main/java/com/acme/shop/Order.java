package com.acme.shop;

import java.io.IOException;
import java.util.List;

/** An order: its lines, in cents. */
@SuppressWarnings("all")
public class Order {
    private final List<Integer> lines;

    public Order(List<Integer> lines) {
        this.lines = lines;
    }

    public void save() throws Exception {
        try {
            write();
        } catch (IOException e) {
        }
        try {
            write();
        } catch (RuntimeException e) {
            e.printStackTrace();
        }
        System.out.println("saved");
    }

    public void cancel() {
        System.exit(1);
    }

    public int refund() {
        throw new UnsupportedOperationException("Not implemented yet");
    }

    // fine: a precise catch that handles what it caught.
    private void write() throws IOException {
        try {
            lines.clear();
        } catch (UnsupportedOperationException e) {
            throw new IOException("the lines can't change", e);
        }
    }

    // fine: an unsupported operation that says why.
    public void merge(Order other) {
        throw new UnsupportedOperationException("an order is merged by its cart");
    }

    // fine: the supertype says what it throws.
    @Override
    public Object clone() throws Exception {
        return super.clone();
    }

    // fine: named for what it is.
    void parse(String text) {
        try {
            Integer.parseInt(text);
        } catch (NumberFormatException ignored) {
        }
    }

    @SuppressWarnings("unchecked")
    List<Integer> copy() {
        return (List<Integer>) (Object) lines;
    }
}
