"""One immutable, complete snapshot per set of session-local example tables."""

from psycopg import errors, sql

QUALITY = ("documents", "issues", "contexts", "records", "local")
MODEL = ("node", "field", "money")


def load_quality(conn, batch):
    if set(batch) != set(QUALITY):
        raise ValueError("expected all five quality tables")
    _load(conn, "q_", [(name, batch[name]) for name in QUALITY])


def load_model(conn, data):
    _load(conn, "iati_", list(zip(MODEL, data, strict=True)))


def _load(conn, prefix, tables):
    # Never resolve these examples against a permanent table. Shared sinks
    # must lock one persistent marker per complete snapshot before inspecting it.
    marker = sql.Identifier("pg_temp", prefix + "complete")
    with conn.transaction(), conn.cursor() as cur:
        cur.execute(sql.SQL("LOCK TABLE {} IN EXCLUSIVE MODE").format(marker))
        cur.execute(sql.SQL("SELECT counts FROM {}").format(marker))
        saved = cur.fetchone()
        counts = [frame.height for _, frame in tables]
        if saved and saved[0] != counts:
            raise ValueError("conflicting replay")
        for name, frame in tables:
            target = sql.Identifier("pg_temp", prefix + name)
            cur.execute(
                "SELECT attname FROM pg_catalog.pg_attribute"
                " WHERE attrelid=%s::regclass AND attnum>0 AND NOT attisdropped"
                " AND attgenerated='' ORDER BY attnum",
                ("pg_temp." + prefix + name,),
            )
            names = [r[0] for r in cur.fetchall()]
            if sorted(names) != sorted(frame.columns):
                raise ValueError("missing or unexpected columns")
            columns = sql.SQL(",").join(map(sql.Identifier, names))
            # Include keys and generated discriminators. Even identical duplicate
            # source rows must fail, regardless of order or destination contents.
            cur.execute(sql.SQL(
                "CREATE TEMP TABLE incoming_snapshot (LIKE {} INCLUDING ALL) ON COMMIT DROP"
            ).format(target))
            try:
                with cur.copy(sql.SQL("COPY pg_temp.incoming_snapshot ({}) FROM STDIN").format(columns)) as writer:
                    for row in frame.select(names).iter_rows():
                        writer.write_row(row)
            except errors.UniqueViolation as exc:
                raise ValueError("duplicate source key") from exc
            if saved:
                cur.execute(sql.SQL("""
                    SELECT EXISTS ((TABLE {} EXCEPT ALL TABLE pg_temp.incoming_snapshot)
                      UNION ALL (TABLE pg_temp.incoming_snapshot EXCEPT ALL TABLE {}))
                """).format(target, target))
                if cur.fetchone()[0]:
                    raise ValueError("conflicting replay")
            else:
                cur.execute(sql.SQL("SELECT EXISTS(TABLE {})").format(target))
                if cur.fetchone()[0]:
                    raise ValueError("unmarked destination")
                cur.execute(sql.SQL("INSERT INTO {} ({}) SELECT {} FROM pg_temp.incoming_snapshot").format(
                    target, columns, columns))
            cur.execute("DROP TABLE pg_temp.incoming_snapshot")
        if not saved:
            cur.execute(sql.SQL("INSERT INTO {} (counts) VALUES (%s)").format(marker), (counts,))
