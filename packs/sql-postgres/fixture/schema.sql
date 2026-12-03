CREATE TABLE accounts (id bigint PRIMARY KEY, email text);
CREATE INDEX idx_accounts_email ON accounts (email);
