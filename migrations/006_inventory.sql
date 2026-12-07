-- Phase 9: products, stock and itemized sales/purchases.
-- Quantities are stored in thousandths of a unit (2.5 kg = 2500), never as floats.

CREATE TABLE products (
    id               UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    business_id      UUID        NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    name             TEXT        NOT NULL,
    normalized_name  TEXT        NOT NULL,
    -- The base unit this product is counted in: kg, litre, piece, packet, box, bag, carton, bottle, meter.
    unit             TEXT        NOT NULL,
    stock_milli      BIGINT      NOT NULL DEFAULT 0,
    created_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    updated_at       TIMESTAMPTZ NOT NULL DEFAULT now(),
    UNIQUE (business_id, normalized_name)
);

CREATE INDEX idx_products_business_recent ON products (business_id, updated_at DESC);

-- Every change to a stock level, with the reason, so the numbers can always be explained.
CREATE TABLE stock_movements (
    id              UUID PRIMARY KEY DEFAULT gen_random_uuid(),
    business_id     UUID        NOT NULL REFERENCES businesses(id) ON DELETE CASCADE,
    product_id      UUID        NOT NULL REFERENCES products(id) ON DELETE CASCADE,
    user_id         UUID        NOT NULL REFERENCES users(id),
    transaction_id  UUID        REFERENCES transactions(id) ON DELETE SET NULL,
    delta_milli     BIGINT      NOT NULL,
    reason          TEXT        NOT NULL CHECK (reason IN ('sale', 'purchase', 'set', 'add', 'remove')),
    created_at      TIMESTAMPTZ NOT NULL DEFAULT now()
);

CREATE INDEX idx_stock_movements_product ON stock_movements (product_id, created_at DESC);

-- A sale or purchase of goods points at its product and records how much.
ALTER TABLE transactions
    ADD COLUMN product_id      UUID REFERENCES products(id) ON DELETE SET NULL,
    ADD COLUMN quantity_milli  BIGINT,
    ADD COLUMN unit            TEXT;