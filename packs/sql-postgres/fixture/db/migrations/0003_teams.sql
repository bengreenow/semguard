-- A table this migration creates is empty: indexing, constraining and adding to it lock
-- nothing anyone waits on.
CREATE TABLE teams (id bigint PRIMARY KEY, owner_id bigint, name text NOT NULL);
CREATE INDEX idx_teams_owner ON teams (owner_id);
ALTER TABLE teams ADD CONSTRAINT fk_teams_owner FOREIGN KEY (owner_id) REFERENCES users (id);
ALTER TABLE teams ADD COLUMN slug text NOT NULL;

-- So is one it creates `IF NOT EXISTS`.
CREATE TABLE IF NOT EXISTS members (id bigint PRIMARY KEY, team_id bigint);
CREATE INDEX IF NOT EXISTS idx_members_team ON members (team_id);

-- A foreign key without a name, on a table that has rows.
ALTER TABLE orders ADD FOREIGN KEY (team_id) REFERENCES teams (id);

-- A serial counts up from a sequence: it has its default.
ALTER TABLE orders ADD COLUMN seq SERIAL NOT NULL;

-- A column with a foreign key, on a table that has rows.
ALTER TABLE orders ADD COLUMN coupon_id bigint REFERENCES coupons (id);

-- Validated in the transaction that added it, a constraint holds its lock while every row
-- is checked.
ALTER TABLE invoices ADD CONSTRAINT fk_invoices_order FOREIGN KEY (order_id) REFERENCES orders (id) NOT VALID;
ALTER TABLE invoices VALIDATE CONSTRAINT fk_invoices_order;
