use fiscaldoc::canvas::{Document, Item};
use fiscaldoc::documents::parse;
use fiscaldoc::text::Fonts;

fn edited(name: &str, from: &str, to: &str) -> Document {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/samples").join(name);
    let xml = std::fs::read_to_string(path).unwrap();
    assert!(xml.contains(from), "ausente na amostra: {from}");
    parse(&xml.replace(from, to), &Fonts::new().unwrap()).unwrap()
}

fn open_sample(name: &str) -> Document {
    edited(name, "", "")
}

fn text(document: &Document) -> String {
    let texts = document.pages.iter().flatten().filter_map(|item| match item {
        Item::Text { content, .. } => Some(content.as_str()),
        _ => None,
    });
    texts.collect::<Vec<_>>().join("\n")
}

fn assert_contains(text: &str, expected: &[&str]) {
    for value in expected {
        assert!(text.contains(value), "ausente: {value}\n{text}");
    }
}

#[test]
fn air_manifest_identifies_the_flight() {
    let text = text(&open_sample("mdfe-300-aereo.xml"));
    assert_contains(
        &text,
        &[
            "Modelo Aéreo de Carga",
            "MARCA DE NACIONALIDADE\nPP\nMARCA DE MATRÍCULA\nZZQ",
            "NÚMERO DO VOO\nAB1234\nDATA DO VOO\n15/09/2026",
            "AERÓDROMO DE EMBARQUE\nCWB\nAERÓDROMO DE DESTINO\nGRU",
        ],
    );
    assert!(!text.contains("RNTRC"));
}

#[test]
fn waterway_manifest_identifies_vessel_terminals_and_units() {
    let text = text(&open_sample("mdfe-300-aquaviario.xml"));
    assert_contains(
        &text,
        &[
            "Modelo Aquaviário de Carga",
            "EMBARCAÇÃO\n0123456789 - NAVIO DE AMOSTRA AURORA\nNÚMERO DA VIAGEM\n77",
            "PORTO DE EMBARQUE\nPT901\nPORTO DE DESTINO\nPT902",
            "Carregamento\n90000001\nTERMINAL FICTICIO LESTE\nCarregamento\n90000002\nTERMINAL FICTICIO NORTE",
            "Descarregamento\n90000003\nTERMINAL FICTICIO SUL",
            "9900000001\nBALSA DE AMOSTRA UM",
            "UNIDADES DE TRANSPORTE E DE CARGA VAZIAS\nRodoviário Reboque AAA0A00, Container ZZZU0000001",
            "Unidade de transporte: Navio NAVIO01 - Unidades de carga: Container ZZZU0000002, Pallet PALETE09",
            "Unidade de transporte: Balsa BALSA01",
        ],
    );
    assert!(!text.contains("RNTRC"));
}

#[test]
fn rail_manifest_identifies_train_and_wagons() {
    let text = text(&open_sample("mdfe-300-ferroviario.xml"));
    assert_contains(
        &text,
        &[
            "Modelo Ferroviário de Carga",
            "PREFIXO DO TREM\nTR98529\nDATA E HORA\n14/09/2026 09:35:20",
            "ORIGEM DO TREM\nZCT\nDESTINO DO TREM\nZST\nQTD. DE VAGÕES CARREGADOS\n6",
            "TONELADA ÚTIL",
            "X99\n99887958\n1\n72,5",
            "B89\n61257958\n6\n71,05",
        ],
    );
    assert!(!text.contains("RNTRC"));
}

#[test]
fn long_trains_continue_on_the_next_page() {
    let wagons: String = (1..=300)
        .map(|i| format!("<vag><serie>S{i:03}</serie><nVag>{i}</nVag><nSeq>{i}</nSeq><TU>1.00</TU></vag>"))
        .collect();
    let document = edited("mdfe-300-ferroviario.xml", "</ferrov>", &format!("{wagons}</ferrov>"));
    assert!(document.pages.len() > 2);
    let text = text(&document);
    assert_contains(&text, &["S001", "S300"]);
    assert!(text.matches("INFORMAÇÕES DOS VAGÕES").count() > 2);
}

#[test]
fn own_vehicles_carry_the_issuer_registration() {
    let road = "mdfe-300-rodoviario.xml";
    assert_contains(&text(&open_sample(road)), &["ABC1D23\nPR\n12345678", "XYZ9W87\nPR\n12345678"]);
    let third_party = "<prop><CPF>11144477735</CPF><xNome>PROPRIETARIO DE AMOSTRA</xNome></prop><tpRod>";
    let text_of = |from, to| text(&edited(road, from, to));
    let rented = text_of("<tpRod>", third_party);
    assert!(!rented.contains("ABC1D23\nPR\n12345678"));
    assert_contains(&rented, &["XYZ9W87\nPR\n12345678"]);
    assert_eq!(text_of("veicTracao", "outro").matches("12345678").count(), 2);
}

#[test]
fn linked_units_follow_each_document() {
    let units = "</chNFe><infUnidTransp><tpUnidTransp>2</tpUnidTransp><idUnidTransp>UNIDTX1</idUnidTransp>\
        <infUnidCarga><tpUnidCarga>1</tpUnidCarga><idUnidCarga>MSCU7654321</idUnidCarga></infUnidCarga></infUnidTransp>\
        <infUnidTransp><tpUnidTransp>9</tpUnidTransp><idUnidTransp>UNIDTX2</idUnidTransp></infUnidTransp>";
    let document = edited("mdfe-300-rodoviario.xml", "</chNFe>", units);
    let expected = "Unidade de transporte: Rodoviário Reboque UNIDTX1 - Unidades de carga: Container MSCU7654321  |  \
        Unidade de transporte: 9 UNIDTX2";
    assert_eq!(text(&document).matches(expected).count(), 9);
    assert!(!text(&open_sample("mdfe-300-rodoviario.xml")).contains("Unidade de transporte"));
}

#[test]
fn paper_documents_of_the_first_layout_are_listed_and_counted() {
    let road = "mdfe-300-rodoviario.xml";
    let paper = "<infDoc><infMunDescarga><xMunDescarga>LONDRINA</xMunDescarga>\
        <infCT><nCT>778</nCT><serie>2</serie><subser>1</subser><dEmi>2016-09-10</dEmi><vCarga>10.00</vCarga></infCT>\
        <infNF><CNPJ>12222333000144</CNPJ><UF>PR</UF><nNF>4455</nNF><serie>3</serie><dEmi>2016-09-10</dEmi>\
        <vNF>10.00</vNF></infNF></infMunDescarga>";
    assert_contains(
        &text(&edited(road, "<infDoc>", paper)),
        &["LONDRINA\nCT\n2-1\n778\n", "LONDRINA\nNF\n12.222.333/0001-44\n3\n4455\n"],
    );
    let counted = text(&edited(road, "<tot>", "<tot><qCT>17</qCT><qNF>23</qNF>"));
    assert_contains(&counted, &["QTD. CT\n17\nQTD. NF\n23\nPESO TOTAL"]);
    let current = text(&open_sample(road));
    assert!(!current.contains("QTD. CT\n") && !current.contains("QTD. NF\n"));
}

#[test]
fn tolls_and_operation_codes_of_the_first_layout_are_printed() {
    let road = "mdfe-300-rodoviario.xml";
    let toll = "<CIOT>123456789012</CIOT><CIOT>210987654321</CIOT><valePed><disp>\
        <CNPJForn>12222333000144</CNPJForn><nCompra>555666</nCompra></disp></valePed></rodo>";
    assert_contains(
        &text(&edited(road, "</rodo>", toll)),
        &["CIOT\n123456789012, 210987654321", "VALE-PEDÁGIO", "11.222.333/0001-81\n12.222.333/0001-44\n555666"],
    );
    assert!(!text(&open_sample(road)).contains("CIOT"));
}

#[test]
fn linked_waybills_and_manifests_are_listed_and_counted() {
    let counts = "<qCTe>12</qCTe><qNFe>34</qNFe><qMDFe>56</qMDFe>";
    let text = text(&edited("mdfe-300-aquaviario.xml", "<qCTe>2</qCTe><qMDFe>1</qMDFe>", counts));
    assert_contains(
        &text,
        &[
            "QTD. CT-E\n12\nQTD. NF-E\n34\nQTD. MDF-E\n56\nPESO TOTAL (TON)\n842,5\n\
                VALOR TOTAL DA CARGA\n948.320,55\nPRODUTO PREDOMINANTE\nARTIGO DE AMOSTRA\n",
            "RIO GRANDE\nCT-e\n11.222.333/0001-81\n1\n000.091.811\n\
                4126 0911 2223 3300 0181 5700 1000 0918 1114 1000 8110\n",
            "RIO GRANDE\nCT-e\n11.222.333/0001-81\n1\n000.091.812\n\
                4126 0911 2223 3300 0181 5700 1000 0918 1214 1000 8126\n",
            "RIO GRANDE\nMDF-e\n11.222.333/0001-81\n1\n000.005.512\n\
                4126 0911 2223 3300 0181 5800 1000 0055 1213 3440 0779\n",
        ],
    );
}

#[test]
fn each_vehicle_shows_its_own_tare_and_capacity() {
    assert_contains(
        &text(&open_sample("mdfe-300-rodoviario.xml")),
        &["TARA (KG)\nCAPACIDADE (KG)\nTração\nABC1D23\nPR\n12345678\n00912345678\n7.800\n23.000\n\
            Reboque\nXYZ9W87\nPR\n12345678\n5.200\n18.000\n"],
    );
}
