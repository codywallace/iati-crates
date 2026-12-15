-- PostgreSQL 16. Session-local demo tables. One validation run per snapshot.
CREATE TEMP TABLE q_documents (
  report_sha256 text PRIMARY KEY, registry_id text NOT NULL, registry_hash text NOT NULL,
  registry_name text, document_url text, file_type text, version text, api_version text,
  ruleset_sha text, codelist_sha text, prefix_source text, valid boolean, report_valid boolean,
  integrity text, status text, detail text, critical numeric(20), errors numeric(20),
  warnings numeric(20), advisories numeric(20), UNIQUE(report_sha256,registry_id,registry_hash)
);
CREATE TEMP TABLE q_issues (
  report_sha256 text REFERENCES q_documents, issue_ordinal bigint, group_ordinal bigint,
  file_scope boolean, identifier text, category text, rule_id text, severity text,
  message text, description text, codelist text,
  PRIMARY KEY(report_sha256,issue_ordinal)
);
CREATE INDEX ON q_issues (report_sha256, group_ordinal);
CREATE TEMP TABLE q_contexts (
  report_sha256 text, issue_ordinal bigint, context_ordinal bigint,
  description text, location text, line_number bigint, column_number bigint,
  PRIMARY KEY(report_sha256, issue_ordinal, context_ordinal),
  FOREIGN KEY(report_sha256, issue_ordinal) REFERENCES q_issues
);
CREATE TEMP TABLE q_records (
  snapshot text, dataset text, record_ordinal bigint CHECK(record_ordinal>0),
  publisher text, source_sha256 text, registry_id text NOT NULL, registry_hash text NOT NULL,
  kind text, identifier text, version text, report_sha256 text, group_ordinal bigint,
  origin text, received_unix bigint, replayed boolean, attribution text, schema_valid boolean,
  established boolean, critical bigint, errors bigint, warnings bigint, advisories bigint,
  unknown_severity bigint, unavailable text, scope text, policy text, decision text,
  included boolean NOT NULL,
  gate_policy text, unknown_disposition text, gate_decision text, gate_included boolean,
  structural_error text, structural_path text, structural_offset bigint,
  local_errors bigint, local_unchecked bigint, local_omitted bigint,
  PRIMARY KEY(snapshot,dataset,record_ordinal),
  FOREIGN KEY(report_sha256,registry_id,registry_hash) REFERENCES q_documents(report_sha256,registry_id,registry_hash),
  CHECK ((unavailable IS NULL)=(report_sha256 IS NOT NULL)),
  CHECK (num_nonnulls(gate_policy,unknown_disposition,gate_decision,gate_included) IN (0,4)),
  CHECK (gate_policy IN ('NoCritical','NoErrors','NoWarnings','Clean')),
  CHECK (unknown_disposition IN ('Keep','Exclude','Abort')),
  CHECK (gate_decision IN ('Pass','Fail','Unknown')),
  CHECK (gate_decision <> 'Unknown' OR unknown_disposition <> 'Abort'),
  CHECK (gate_included = (gate_decision='Pass' OR
        (gate_decision='Unknown' AND unknown_disposition='Keep'))),
  CHECK (decision IN ('Pass','Fail','Unknown')),
  CHECK (group_ordinal IS NULL OR attribution='Unique')
);
CREATE TEMP TABLE q_local (
  snapshot text, dataset text, record_ordinal bigint, diagnostic_ordinal bigint,
  layer text, severity text, code text, message text, path text, offset_bytes bigint, occurrence bigint,
  PRIMARY KEY(snapshot,dataset,record_ordinal,diagnostic_ordinal),
  FOREIGN KEY(snapshot,dataset,record_ordinal) REFERENCES q_records
);
CREATE TEMP VIEW publisher_quality AS
SELECT snapshot,publisher,kind,count(*) AS records,
  count(*) FILTER (WHERE included) AS included,
  count(*) FILTER (WHERE NOT included) AS excluded,
  count(*) FILTER (WHERE unavailable IS NOT NULL) AS unavailable,
  count(*) FILTER (WHERE decision='Unknown' OR (decision IS NULL AND established IS NOT TRUE)) AS unresolved,
  count(*) FILTER (WHERE local_errors>0) AS local_errors,
  count(*) FILTER (WHERE established AND errors>0) AS official_errors
FROM q_records GROUP BY snapshot,publisher,kind;
-- Use EXISTS for all issue and context selections. Never total a fact after
-- joining directly to the individual matching messages.
CREATE TEMP VIEW q_affected AS
SELECT r.* FROM q_records r WHERE r.established AND EXISTS (
  SELECT FROM q_issues i WHERE i.report_sha256=r.report_sha256
  AND i.group_ordinal=r.group_ordinal AND NOT i.file_scope
  AND i.severity IN ('critical','error','danger')
);
-- Compare an identifier only within the same dataset and publisher when
-- both revisions independently establish the occurrence.
CREATE TEMP VIEW q_change AS
SELECT a.dataset,a.publisher,a.identifier,a.snapshot AS old_snapshot,b.snapshot AS new_snapshot,
  a.registry_hash AS old_revision,b.registry_hash AS new_revision,b.errors-a.errors AS delta
FROM q_records a JOIN q_records b USING (dataset,publisher,registry_id,kind,identifier)
WHERE a.established AND b.established AND a.registry_hash<>b.registry_hash;

CREATE TEMP VIEW q_no_errors AS
SELECT * FROM q_records WHERE kind='Activity' AND scope='Activity'
  AND gate_policy='NoErrors' AND unknown_disposition='Exclude'
  AND gate_included AND gate_decision='Pass';

CREATE TEMP TABLE q_complete (singleton boolean PRIMARY KEY DEFAULT true CHECK (singleton), counts bigint[] NOT NULL);
