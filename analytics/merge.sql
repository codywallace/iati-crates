INSERT INTO iati_flow
SELECT snapshot,dataset,activity_ordinal,transaction_ordinal,activity_id,ref,type_code,
       transaction_date,value_date,amount,raw_currency,currency,inherited,
       provider_ref,receiver_ref,reporting_org
FROM incoming ON CONFLICT DO NOTHING;
INSERT INTO iati_valuation
SELECT snapshot,dataset,activity_ordinal,transaction_ordinal,target,rate_snapshot,
       'monthly-value-date-even28/v1',converted_28,series_from,series_to,quote_from,quote_to,valuation_id,direction_from,direction_to
FROM incoming WHERE converted_28 IS NOT NULL ON CONFLICT DO NOTHING;
-- An existing key is idempotent only if its stored content agrees.
DO $$
BEGIN
 IF EXISTS (
   SELECT snapshot,dataset,activity_ordinal,transaction_ordinal,activity_id,ref,type_code,
          transaction_date,value_date,amount,raw_currency,currency,inherited,
          provider_ref,receiver_ref,reporting_org FROM incoming
   EXCEPT SELECT * FROM iati_flow
 ) OR EXISTS (
   SELECT snapshot,dataset,activity_ordinal,transaction_ordinal,target,rate_snapshot,
          'monthly-value-date-even28/v1',converted_28,series_from,series_to,quote_from,quote_to,valuation_id,direction_from,direction_to
   FROM incoming WHERE converted_28 IS NOT NULL
   EXCEPT SELECT * FROM iati_valuation
 ) THEN RAISE EXCEPTION 'Conflicting content for an existing occurrence or valuation';
 END IF;
END $$;
