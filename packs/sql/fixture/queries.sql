-- ============ ORDERS ============
-- TODO: fix later
-- Refactored billing query
-- JIRA-42
-- Note:
-- Legacy query
-- Fetch all orders
-- 🚀 ship it
-- SELECT id FROM old_orders;
SELECT * FROM orders NATURAL JOIN customers;
DELETE FROM orders;
UPDATE orders SET status = 'closed';
TRUNCATE TABLE audit_log;
DROP TABLE temp_orders;

SELECT id FROM users WHERE deleted_at = NULL;
SELECT id FROM users WHERE deleted_at <> NULL;
SELECT id FROM users WHERE deleted_at IS NULL;
SELECT id FROM users WHERE id NOT IN (SELECT user_id FROM bans);
SELECT id FROM users WHERE id NOT IN (1, 2);
SELECT id FROM users WHERE NOT EXISTS (SELECT 1 FROM bans WHERE bans.user_id = users.id);
GRANT ALL ON users TO bob;
GRANT SELECT ON users TO PUBLIC;
GRANT SELECT ON users TO reporting;
CREATE TABLE events (id bigint, name text);
CREATE TABLE accounts (id bigint PRIMARY KEY, name text);
CREATE TABLE memberships (user_id bigint, group_id bigint, PRIMARY KEY (user_id, group_id));
CREATE TEMPORARY TABLE scratch (id bigint);
ALTER TABLE users DROP COLUMN nickname;
SELECT id FROM users WHERE name LIKE '%son';
SELECT id FROM users WHERE name LIKE 'Jo%';
-- A `*` the query around it narrows: counted, tested for, or selected from.
SELECT count(*) FROM orders;
SELECT id FROM users WHERE EXISTS (SELECT * FROM orders WHERE orders.user_id = users.id);
SELECT id FROM (SELECT * FROM orders) recent;
WITH open_orders AS (SELECT * FROM orders) SELECT id FROM open_orders;
INSERT INTO orders_archive SELECT * FROM orders;
DO $$
BEGIN
  IF NOT EXISTS (SELECT * FROM pg_type WHERE typname = 'order_state') THEN
    CREATE TYPE order_state AS ENUM ('open', 'closed');
  END IF;
END;
$$;
DO $$
DECLARE
    batch integer;
BEGIN
    FOR batch IN SELECT * FROM generate_series(1, 10) LOOP
        RAISE NOTICE 'batch %', batch;
    END LOOP;
END;
$$;
SELECT * FROM refunds;
