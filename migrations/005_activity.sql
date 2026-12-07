-- Phase 7: remember when each person last messaged us.
-- WhatsApp only allows free-form replies within 24 hours of that moment.

CREATE TABLE user_activity (
    user_id          UUID PRIMARY KEY REFERENCES users(id) ON DELETE CASCADE,
    last_inbound_at  TIMESTAMPTZ NOT NULL DEFAULT now()
);