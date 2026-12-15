"""Regenerate wholly invented transactions and illustrative SDMX data. No external inputs."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
from xml.etree import ElementTree as xml

BASE = Path(__file__).resolve().parents[1] / "crates"
FX = BASE / "iati-fx/tests/data"
FLOWS = BASE / "iati-crates/tests/data"


def month(index):
    return 2016 + index // 12, index % 12 + 1


def publication(name, default, flows, extra=0):
    root = xml.Element("iati-activities", version="2.03")
    for i in range(extra + 1):
        a = xml.SubElement(root, "iati-activity", {"default-currency": default, "xml:lang": "en"})
        xml.SubElement(a, "iati-identifier").text = "XM-DEMO-" + (str(i) if i else name)
        for field, attrs in (("reporting-org", {"ref": "XM-DEMO", "type": "21"}),
                             ("title", {}), ("description", {}),
                             ("participating-org", {"ref": "XM-DEMO", "role": "1"})):
            xml.SubElement(xml.SubElement(a, field, attrs), "narrative").text = "Synthetic example"
        xml.SubElement(a, "activity-status", code="2")
        xml.SubElement(a, "activity-date", {"type": "1", "iso-date": "2015-01-01"})
        if i:
            continue
        for j, (currency, amount, code) in enumerate(flows):
            year, m = month(j % 36)
            t = xml.SubElement(a, "transaction")
            xml.SubElement(t, "transaction-type", code=str(code))
            xml.SubElement(t, "transaction-date", {"iso-date": f"{year+1}-01-01"})
            value = xml.SubElement(t, "value", {"value-date": f"{year}-{m:02}-15"})
            if currency:
                value.set("currency", currency)
            value.text = str(amount)
    xml.indent(root)
    return xml.tostring(root) + b"\n"


def encode(data):
    return json.dumps(data, separators=(",", ":")).encode()


def wire(areas, direction, periods, values):
    dims = [("COUNTRY", areas), ("INDICATOR", [direction]),
            ("TYPE_OF_TRANSFORMATION", ["PA_RT"]), ("FREQUENCY", ["M"])]
    structure = {
        "links": [{"urn": "urn:sdmx:org.sdmx.infomodel.datastructure.Dataflow=IMF.STA:ER(DEMO)"}],
        "dimensions": {
            "series": [{"id": key, "keyPosition": i, "values": [{"id": x} for x in choices]}
                       for i, (key, choices) in enumerate(dims)],
            "observation": [{"id": "TIME_PERIOD", "keyPosition": 4,
                             "values": [{"value": f"{y}-M{m:02}"} for y, m in periods]}]},
        "attributes": {"series": [{"id": "SCALE", "values": [{"id": "0"}]}],
                       "observation": [{"id": "DECIMALS"}, {"id": "COMMENT"},
                                       {"id": "STATUS", "values": [{"id": "A"}]}]},
        "measures": {"observation": [{"id": "OBS_VALUE"}]}}
    series = {f"{i}:0:0:0": {"attributes": [0], "observations": {
        str(j): [value, None, 0, None] for j, value in enumerate(rates)}}
        for i, rates in enumerate(values)}
    return encode({"data": {"structures": [structure], "dataSets": [
        {"structure": 0, "action": "Replace", "series": series}]}})


def generate():
    # The original scenario filenames are stable inputs to downstream examples.
    yield FLOWS / "usaid.xml", publication("USD", "USD", [(None, 100, 3)] * 200
                                         + [(None, 25, 3), ("USD", -15, 3)], 18)
    yield FLOWS / "wwf.xml", publication("MULTI", "GBP", [
        ("CNY", 350000, 3), ("CNY", 70, 3), (None, 800, 3)])
    yield FLOWS / "malaria.xml", publication("SIGNED", "GBP",
        [(None, 8, 3), ("NGN", 100, 3)] * 90 + [(None, -8, 3), ("NGN", -100, 3)]
        + [(None, 35, 4)] * 16)
    periods = [month(i) for i in range(63)]
    areas = ["CHN", "GBR", "NGA"]
    # Synthetic December teaching quote yields 111.31 after the USD reversal.
    values = [["7"] + ["5"] * 62, ["0.76156" if i == 47 else "0.8" for i in range(63)],
              ["100"] * 63]
    raw = wire(areas, "XDC_USD", periods, values)
    yield FX / "imf-63.json", raw
    observations = [{"currency": c, "period": {"year": y, "month": m},
                     "series": f"{area}.XDC_USD.PA_RT.M", "direction": "UnitsPerUsd", "rate": r}
                    for area, c, rates in zip(areas, ["CNY", "GBP", "NGN"], values)
                    for (y, m), r in zip(periods, rates)]
    yield FLOWS / "rates.json", encode({"format": "iati-fx/monthly-average/v1",
        "provider": "Synthetic", "revision": sha256(raw).hexdigest(), "mapping": "demo",
        "observations": observations})
    for area, direction, rate in [("DNK", "XDC_USD", "8"), ("DNK", "USD_XDC", "0.125"),
                                  ("G163", "XDC_USD", "0.9")]:
        yield FX / f"{area}.{direction}.json", wire([area], direction, [(2024, 3)], [[rate]])


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--write", action="store_true")
    args = parser.parse_args()
    for path, data in generate():
        if args.write and not path.is_symlink():
            path.write_bytes(data)
        if path.is_symlink() or path.read_bytes() != data:
            raise ValueError(f"Unexpected synthetic fixture {path}")
