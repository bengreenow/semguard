SELECT id FROM orders WITH (NOLOCK) WHERE total > 10;
SELECT id FROM orders WHERE total > 10;
SET TRANSACTION ISOLATION LEVEL READ UNCOMMITTED;
CREATE TABLE legacy (id int PRIMARY KEY, notes ntext, pic image, body text);
CREATE TABLE modern (id int PRIMARY KEY, notes nvarchar(max));
