// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
#![cfg(feature = "full")]
use iati_arrow::relational::Source;

#[test]
fn distinct_stock_repayment_and_forecast_grains() {
    let xml = r#"<iati-activities version="2.03"><iati-activity default-currency="USD"><iati-identifier>X</iati-identifier><reporting-org ref="X" type="21"><narrative>X</narrative></reporting-org><title><narrative>A</narrative></title><description><narrative>B</narrative></description><participating-org role="1" ref="X"><narrative>X</narrative></participating-org><activity-status code="2"/><activity-date type="1" iso-date="2020-01-01"/><crs-add><loan-status year="2020" value-date="2020-01-01"><interest-received>12</interest-received><principal-outstanding>200</principal-outstanding><principal-arrears>12</principal-arrears><interest-arrears>12</interest-arrears></loan-status></crs-add><fss extraction-date="2020-01-01"><forecast year="2021" currency="EUR" value-date="2020-01-01">345</forecast><forecast year="2022">345</forecast></fss></iati-activity></iati-activities>"#;
    let tables = |x: &str| {
        let root = iati_schema::parse(x.as_bytes(), Default::default()).unwrap();
        Source {
            snapshot: "s",
            dataset: "d",
            ordinal: 1,
        }
        .tables(root.child("iati-activity").unwrap(), "en")
    };
    let explicit =
        tables(&xml.replace("loan-status year", "loan-status currency='CHF' year")).unwrap();
    assert_eq!(
        explicit
            .money
            .column_by_name("currency_source")
            .unwrap()
            .as_any()
            .downcast_ref::<arrow_array::LargeStringArray>()
            .unwrap()
            .value(0),
        "loan-status"
    );
    let money = tables(xml).unwrap().money;
    assert_eq!(money.num_rows(), 6);
    let text = |key: &str| {
        money
            .column_by_name(key)
            .unwrap()
            .as_any()
            .downcast_ref::<arrow_array::LargeStringArray>()
            .unwrap()
    };
    assert_eq!(text("currency").value(0), "USD");
    assert_eq!(text("currency_source").value(0), "default-currency");
    assert_eq!(text("currency").value(4), "EUR");
    assert_eq!(text("value_date").value(4), "2020-01-01");
    assert_eq!(text("year").value(4), "2021");
    assert_eq!(text("year").value(5), "2022");
    for value in ["345.0000000000001", "100000000000000000000000000"] {
        assert!(tables(&xml.replace(">345<", &format!(">{value}<"))).is_err());
    }
    assert!(tables(&xml.replace(">345<", ">99999999999999999999999999.999999999999<")).is_ok());
}
