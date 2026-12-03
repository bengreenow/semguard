package com.acme.shop;

import java.io.BufferedReader;
import java.io.FileInputStream;
import java.io.FileReader;
import java.io.IOException;
import java.sql.Connection;
import java.sql.PreparedStatement;
import java.sql.SQLException;
import java.sql.Statement;
import java.util.List;
import java.util.Optional;

public class Defects {
    @Autowired
    private String injectedService;

    @Transactional
    private void privateTransactional() {}

    @Transactional
    public void publicTransactional() {}

    void badResource(String path) throws IOException {
        FileInputStream in = new FileInputStream(path);
        in.read();
    }

    void goodResource(String path) throws IOException {
        try (FileInputStream in = new FileInputStream(path)) {
            in.read();
        }
    }

    boolean badStringCompare(String s) {
        return s == "admin";
    }

    boolean goodStringCompare(String s) {
        return "admin".equals(s);
    }

    String badOptionalGet(List<String> items) {
        Optional<String> foundOpt = items.stream().findFirst();
        return foundOpt.get();
    }

    String goodOptionalGet(List<String> items) {
        Optional<String> foundOpt = items.stream().findFirst();
        if (foundOpt.isPresent()) {
            return foundOpt.get();
        }
        return "";
    }

    Optional<String> badNullOptional() {
        return null;
    }

    Optional<String> goodEmptyOptional() {
        return Optional.empty();
    }

    void badSql(Statement stmt, Connection conn, String id) throws SQLException {
        stmt.executeQuery("SELECT * FROM orders WHERE id = " + id);
        PreparedStatement ps = conn.prepareStatement(String.format("SELECT * FROM orders WHERE id = %s", id));
        ps.close();
    }

    void goodSql(Connection conn, String id) throws SQLException {
        try (PreparedStatement ps = conn.prepareStatement("SELECT * FROM orders WHERE id = ?")) {
            ps.setString(1, id);
        }
    }

    void badSync() {
        synchronized ("global-lock") {
            System.gc();
        }
    }

    void badThreadRun() {
        new Thread(() -> {}).run();
    }

    void goodThreadStart() {
        new Thread(() -> {}).start();
    }

    void badInterrupted() {
        try {
            Thread.sleep(10);
        } catch (InterruptedException e) {
            // swallowed without re-interrupting
        }
    }

    void goodInterrupted() {
        try {
            Thread.sleep(10);
        } catch (InterruptedException e) {
            Thread.currentThread().interrupt();
        }
    }

    static class BadKey {
        final String id;
        BadKey(String id) { this.id = id; }
        @Override
        public boolean equals(Object o) { return o instanceof BadKey; }
    }

    static class GoodKey {
        final String id;
        GoodKey(String id) { this.id = id; }
        @Override
        public boolean equals(Object o) { return o instanceof GoodKey; }
        @Override
        public int hashCode() { return id.hashCode(); }
    }
}
