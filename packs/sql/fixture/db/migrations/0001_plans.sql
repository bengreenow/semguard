CREATE TABLE plans (name text NOT NULL);
ALTER TABLE plans ADD PRIMARY KEY (name);
CREATE TABLE plan_limits (plan text NOT NULL, seats integer NOT NULL);
ALTER TABLE plan_limits ADD CONSTRAINT plan_limits_pkey PRIMARY KEY (plan);
ALTER TABLE users ADD COLUMN plan text;
UPDATE users SET plan = 'free';
DELETE FROM sessions;
CREATE TABLE plan_audit (plan text NOT NULL, at timestamptz NOT NULL);
