-- Run inside a transaction. The event key identifies an occurrence, even
-- when two transactions have identical dates and values or no publisher ref.
SET LOCAL search_path = pg_temp, pg_catalog;
CREATE TEMP TABLE IF NOT EXISTS iati_flow (
  snapshot text NOT NULL, dataset text NOT NULL,
  activity_ordinal bigint NOT NULL CHECK (activity_ordinal > 0),
  transaction_ordinal bigint NOT NULL CHECK (transaction_ordinal > 0),
  activity_id text NOT NULL, ref text, type_code text NOT NULL,
  transaction_date date NOT NULL, value_date date,
  amount numeric NOT NULL CHECK (scale(amount) <= 12 AND abs(amount) < 1e26),
  raw_currency text, currency text NOT NULL, inherited boolean NOT NULL,
  provider_ref text, receiver_ref text, reporting_org text,
  CHECK (inherited = (raw_currency IS NULL) AND (inherited OR currency = raw_currency)),
  PRIMARY KEY (snapshot, dataset, activity_ordinal, transaction_ordinal)
);
CREATE TEMP TABLE IF NOT EXISTS iati_valuation (
  snapshot text NOT NULL, dataset text NOT NULL, activity_ordinal bigint NOT NULL,
  transaction_ordinal bigint NOT NULL, target text NOT NULL,
  rate_snapshot text NOT NULL, policy text NOT NULL,
  amount numeric NOT NULL CHECK (scale(amount) <= 28 AND abs(amount) < 'Infinity'::numeric),
  series_from text, series_to text, quote_from numeric, quote_to numeric,
  valuation_id text NOT NULL, direction_from text, direction_to text,
  PRIMARY KEY (snapshot, dataset, activity_ordinal, transaction_ordinal, valuation_id),
  FOREIGN KEY (snapshot, dataset, activity_ordinal, transaction_ordinal)
    REFERENCES iati_flow (snapshot, dataset, activity_ordinal, transaction_ordinal)
);
CREATE TEMP TABLE incoming (
  LIKE iati_flow INCLUDING CONSTRAINTS, target text, rate_snapshot text,
  converted_28 numeric, series_from text, series_to text, quote_from numeric, quote_to numeric,
  valuation_id text, direction_from text, direction_to text,
  PRIMARY KEY (snapshot, dataset, activity_ordinal, transaction_ordinal),
  CHECK ((converted_28 IS NULL AND target IS NULL AND rate_snapshot IS NULL AND valuation_id IS NULL
          AND series_from IS NULL AND series_to IS NULL)
    OR (converted_28 IS NOT NULL AND type_code = '3' AND target IS NOT NULL
        AND rate_snapshot IS NOT NULL AND valuation_id IS NOT NULL AND value_date IS NOT NULL
        AND (series_from IS NOT NULL) = (currency <> target AND currency <> 'USD')
        AND (series_to IS NOT NULL) = (currency <> target AND target <> 'USD'))),
  CHECK ((series_from IS NULL) = (quote_from IS NULL)
         AND (series_from IS NULL) = (direction_from IS NULL)
         AND direction_from IN ('UnitsPerUsd', 'UsdPerUnit')
         AND quote_from > 0 AND quote_from < 'Infinity'::numeric),
  CHECK ((series_to IS NULL) = (quote_to IS NULL)
         AND (series_to IS NULL) = (direction_to IS NULL)
         AND direction_to IN ('UnitsPerUsd', 'UsdPerUnit')
         AND quote_to > 0 AND quote_to < 'Infinity'::numeric)
) ON COMMIT DROP;
