"""Reproduce minimised Solr shapes verified in tests/gateway.rs. All values are synthetic."""

import json
from pathlib import Path

out = Path(__file__).resolve().parents[1] / "crates/iati-json/tests/data"
out.mkdir(exist_ok=True)
day = "2020-03-31"
start = "2020-01-01"
end = "2020-12-31"
ident = "XM-TEST-1"
value = [{"@currency": "USD", "@value-date": day, "text()": "-123.4500"}]
activity = {
    "@default-currency": "GBP",
    "@xml:lang": "en",
    "iati-identifier": [{"text()": ident}],
    "reporting-org": [
        {"@ref": "XM-TEST", "@type": "21", "narrative": [{"text()": "Example"}]}
    ],
    "title": [{"narrative": [{"text()": "Test"}]}],
    "description": [{"narrative": [{"text()": "Synthetic data"}]}],
    "participating-org": [
        {"@ref": "XM-TEST", "@role": "1", "narrative": [{"text()": "Example"}]}
    ],
    "activity-status": [{"@code": "2"}],
    "activity-date": [{"@type": "1", "@iso-date": start}],
    "recipient-country": [{"@code": "GB"}],
    "sector": [{"@code": "11110"}],
    "transaction": [
        {
            "transaction-type": [{"@code": "3"}],
            "transaction-date": [{"@iso-date": day}],
            "value": value,
        }
    ],
    "budget": [
        {
            "@type": "1",
            "period-start": [{"@iso-date": start}],
            "period-end": [{"@iso-date": end}],
            "value": value,
        }
    ],
}
fields = {
    "activity": {
        "iati_json": json.dumps({"iati-activity": [activity]}, separators=(",", ":"))
    },
    "transaction": {
        "transaction_transaction_type_code": ["3"],
        "transaction_transaction_date_iso_date": [day + "T00:00:00Z"],
        "transaction_value": [-123.45],
        "transaction_value_currency": ["USD"],
        "transaction_value_value_date": [day + "T00:00:00Z"],
    },
    "budget": {
        "budget_type": ["1"],
        "budget_value": [-123.45],
        "budget_value_currency": ["USD"],
        "budget_value_value_date": [day + "T00:00:00Z"],
        "budget_period_start_iso_date": [start + "T00:00:00Z"],
        "budget_period_end_iso_date": [end + "T00:00:00Z"],
    },
}
for collection, body in fields.items():
    rows = [dict(id=f"source-{n}", iati_identifier=ident, **body) for n in (1, 2)]
    page = {
        "responseHeader": {"status": 0},
        "response": {"numFoundExact": True, "numFound": 2, "start": 0, "docs": rows},
    }
    (out / (collection + ".json")).write_text(
        json.dumps(page, indent=2, sort_keys=True) + "\n"
    )
