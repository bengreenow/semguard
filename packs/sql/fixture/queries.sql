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
