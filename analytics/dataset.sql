-- DuckDB queries for a dataset written by `iati export`.
-- The views come from the command, which names the files of one export:
--
--     (iati sql iati-data; cat analytics/dataset.sql) | duckdb
--
-- or keep them in a database file with `iati sql iati-data | duckdb iati.duckdb`.
-- Each query is one statement. Copy the statements you need into your own session.

-- name: totals
-- How much moved, by transaction type, reporting year and currency?
-- Type 3 is a disbursement. Negative amounts are refunds and stay in the sum.
-- An empty currency groups the amounts whose publisher declared none.
SELECT type_code,
       year(transaction_date) AS year,
       currency,
       count(*) AS transactions,
       sum(amount) AS amount
FROM transactions
GROUP BY ALL
ORDER BY ALL;

-- name: sector_filter
-- Disbursements of activities working in primary education. The activity in the
-- sample declares two matching sectors. EXISTS keeps each payment once, where a
-- join to the sector rows would repeat it.
SELECT year(t.transaction_date) AS year,
       t.currency,
       count(*) AS transactions,
       sum(t.amount) AS amount
FROM transactions AS t
WHERE t.type_code = '3'
  AND EXISTS (
      SELECT 1
      FROM allocations AS a
      WHERE (a.snapshot, a.dataset, a.activity_ordinal)
          = (t.snapshot, t.dataset, t.activity_ordinal)
        AND a.dimension = 'sector'
        AND a.code IN ('11110', '11120')
  )
GROUP BY ALL
ORDER BY ALL;

-- name: recipients
-- Disbursements divided once among recipient countries and regions. An amount
-- that could not be attributed keeps an empty code and says why in basis.
SELECT year(transaction_date) AS year,
       code,
       CASE WHEN code IS NULL THEN basis END AS basis,
       currency,
       sum(amount) AS amount
FROM recipients
WHERE type_code = '3'
GROUP BY ALL
ORDER BY ALL;

-- name: reconcile_recipients
-- The parts of every transaction add up to its amount. Expect no rows.
SELECT snapshot, dataset, activity_ordinal, transaction_ordinal, t.amount, p.parts
FROM transactions AS t
FULL JOIN (
    SELECT snapshot, dataset, activity_ordinal, transaction_ordinal, sum(amount) AS parts
    FROM recipients
    GROUP BY ALL
) AS p USING (snapshot, dataset, activity_ordinal, transaction_ordinal)
WHERE t.amount IS DISTINCT FROM p.parts;

-- name: reconcile_sectors
SELECT snapshot, dataset, activity_ordinal, transaction_ordinal, t.amount, p.parts
FROM transactions AS t
FULL JOIN (
    SELECT snapshot, dataset, activity_ordinal, transaction_ordinal, sum(amount) AS parts
    FROM sectors
    GROUP BY ALL
) AS p USING (snapshot, dataset, activity_ordinal, transaction_ordinal)
WHERE t.amount IS DISTINCT FROM p.parts;

-- name: trace
-- The transactions behind one total: disbursements in pounds sterling during 2020.
-- dataset, activity_ordinal and transaction_ordinal locate each one in its source file.
SELECT dataset, activity_ordinal, transaction_ordinal, activity_id,
       transaction_date, value_date, amount
FROM transactions
WHERE type_code = '3' AND year(transaction_date) = 2020 AND currency = 'GBP'
ORDER BY ALL;
