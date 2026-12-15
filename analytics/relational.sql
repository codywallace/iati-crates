-- PostgreSQL 16. This example creates session-local objects only.
CREATE TEMP TABLE iati_node (
    snapshot text, dataset text, record_ordinal bigint, node_id bigint,
    parent_id bigint, position bigint NOT NULL, version text NOT NULL,
    kind text NOT NULL, namespace text, schema_path text, language text,
    PRIMARY KEY (snapshot,dataset,record_ordinal,node_id),
    FOREIGN KEY (snapshot,dataset,record_ordinal,parent_id)
        REFERENCES iati_node DEFERRABLE INITIALLY DEFERRED
);
CREATE TEMP TABLE iati_field (
    snapshot text, dataset text, record_ordinal bigint, node_id bigint,
    position bigint, attribute text, namespace text, raw text NOT NULL,
    codelist text, label text,
    is_attribute boolean GENERATED ALWAYS AS (attribute IS NOT NULL) STORED,
    PRIMARY KEY (snapshot,dataset,record_ordinal,node_id,is_attribute,position),
    FOREIGN KEY (snapshot,dataset,record_ordinal,node_id) REFERENCES iati_node
);
CREATE TEMP TABLE iati_money (
    snapshot text, dataset text, record_ordinal bigint, node_id bigint,
    field_id bigint NOT NULL, amount_path text NOT NULL,
    currency_source text NOT NULL, year text,
    kind text NOT NULL, transaction_ordinal bigint, type_code text, type_label text,
    transaction_date text, period_start text, period_end text, value_date text,
    currency text, amount numeric NOT NULL CHECK (abs(amount)<1e26 AND trunc(amount,12)=amount),
    PRIMARY KEY (snapshot,dataset,record_ordinal,field_id),
    FOREIGN KEY (snapshot,dataset,record_ordinal,field_id) REFERENCES iati_node,
    FOREIGN KEY (snapshot,dataset,record_ordinal,node_id) REFERENCES iati_node,
    CHECK ((kind='transaction') = (transaction_ordinal IS NOT NULL)),
    UNIQUE (snapshot,dataset,record_ordinal,transaction_ordinal)
);
CREATE TEMP VIEW actual_disbursements AS
    SELECT * FROM iati_money WHERE kind='transaction' AND type_code='3';
-- This is an existence filter. Joining one fact to every matching child multiplies flows.
CREATE TEMP VIEW by_sector_example AS
    SELECT currency, sum(amount) AS total FROM actual_disbursements AS t
    WHERE EXISTS (
        SELECT 1 FROM iati_node n
        JOIN iati_field f USING (snapshot,dataset,record_ordinal,node_id)
        WHERE (n.snapshot,n.dataset,n.record_ordinal)=(t.snapshot,t.dataset,t.record_ordinal)
          AND n.schema_path='/iati-activities/iati-activity/sector'
          AND f.attribute='code' AND f.codelist='Sector' AND f.raw='11110'
    ) GROUP BY currency;

CREATE TEMP TABLE iati_complete (singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton), counts bigint[] NOT NULL);
