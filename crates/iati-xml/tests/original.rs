// SPDX-License-Identifier: AGPL-3.0-only
// 2026 project edition. Retain applicable earlier grants and attribution in THIRD-PARTY-NOTICES.md.
mod tests {
    use iati_types::{NaiveDate, TxType};
    use iati_xml::*;
    use rust_decimal::Decimal;

    #[test]
    fn parse_minimal_activity_with_one_tx() {
        let xml = r#"
        <iati-activity default-currency="USD">
            <iati-identifier>IATI-XYZ-12345</iati-identifier>
            <transaction>
                <transaction-type code="3"/>
                <transaction-date iso-date="2023-05-01"/>
                <value currency="EUR" value-date="2023-05-02">50.00</value>
            </transaction>
        </iati-activity>
        "#;

        let act = parse_activity(xml).expect("parsed");
        assert_eq!(act.iati_identifier, "IATI-XYZ-12345");
        assert_eq!(act.default_currency.as_ref().unwrap().as_str(), "USD");
        assert_eq!(act.transactions.len(), 1);

        let tx = &act.transactions[0];
        assert!(matches!(tx.tx_type, TxType::Disbursement));
        assert_eq!(tx.date, NaiveDate::from_ymd_opt(2023, 5, 1).unwrap());
        assert_eq!(tx.value.amount, Decimal::new(5000, 2));
        assert_eq!(tx.value.currency.as_ref().unwrap().as_str(), "EUR");
        assert_eq!(
            tx.value.value_date.unwrap(),
            NaiveDate::from_ymd_opt(2023, 5, 2).unwrap()
        );
    }

    #[test]
    fn parse_two_activities_from_wrapper() {
        let xml = r#"
        <iati-activities version="2.03">
            <iati-activity default-currency="USD">
                <iati-identifier>ACT-1</iati-identifier>
                <transaction>
                    <transaction-type code="3"/>
                    <transaction-date iso-date="2023-01-01"/>
                    <value currency="USD" value-date="2023-01-01">10.00</value>
                </transaction>
            </iati-activity>
            <iati-activity default-currency="EUR">
                <iati-identifier>ACT-2</iati-identifier>
                <transaction>
                    <transaction-type code="4"/>
                    <transaction-date iso-date="2023-02-02"/>
                    <value currency="EUR" value-date="2023-02-03">20.00</value>
                </transaction>
            </iati-activity>
        </iati-activities>
        "#;

        let acts = parse_activities(xml).expect("parsed doc");
        assert_eq!(acts.len(), 2);
        assert_eq!(acts[0].iati_identifier, "ACT-1");
        assert_eq!(acts[1].iati_identifier, "ACT-2");
    }

    #[test]
    fn empty_value_element_errors() {
        // <value .../> without amount text should yield Missing("value")
        let xml = r#"
        <iati-activity>
            <iati-identifier>ACT-EMPTY</iati-identifier>
            <transaction>
                <transaction-type code="3"/>
                <transaction-date iso-date="2023-05-01"/>
                <value currency="USD" value-date="2023-05-01"/>
            </transaction>
        </iati-activity>
        "#;

        let err = parse_activity(xml).unwrap_err();
        assert!(err.to_string().contains("missing value"));
    }
}
