-- morph:nontransactional
ALTER TABLE invoices VALIDATE CONSTRAINT fk_invoices_order;
ALTER TABLE refunds ADD CONSTRAINT fk_refunds_order FOREIGN KEY (order_id) REFERENCES orders (id) NOT VALID;
ALTER TABLE refunds VALIDATE CONSTRAINT fk_refunds_order;
