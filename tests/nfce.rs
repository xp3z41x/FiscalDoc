use fiscaldoc::canvas::{Document, Item};
use fiscaldoc::documents::{open, parse};
use fiscaldoc::text::Fonts;
use std::path::PathBuf;

const SAMPLES: [&str; 8] = [
    "cnpj-alfanumerico",
    "consumidor-estrangeiro",
    "contingencia-offline",
    "desconto-e-acrescimo",
    "homologacao",
    "muitos-itens",
    "sem-suplementares",
    "varios-pagamentos",
];

fn path(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(format!("tests/samples/nfce-{name}.xml"))
}

fn render(name: &str) -> Document {
    open(&path(name), &Fonts::new().unwrap()).unwrap()
}

fn render_edited(edits: &[(&str, &str)]) -> Document {
    let mut xml = std::fs::read_to_string(path("cnpj-alfanumerico")).unwrap();
    for (from, to) in edits {
        assert!(xml.contains(from), "{from}");
        xml = xml.replace(from, to);
    }
    parse(&xml, &Fonts::new().unwrap()).unwrap()
}

fn page_texts(page: &[Item]) -> Vec<&str> {
    page.iter()
        .filter_map(|item| match item {
            Item::Text { content, .. } => Some(content.as_str()),
            _ => None,
        })
        .collect()
}

fn texts(document: &Document) -> Vec<&str> {
    document.pages.iter().flat_map(|page| page_texts(page)).collect()
}

fn value_of<'d>(texts: &[&'d str], label: &str) -> Option<&'d str> {
    texts.iter().position(|text| *text == label).map(|index| texts[index + 1])
}

fn qr_codes(document: &Document) -> usize {
    document.pages.iter().flatten().filter(|item| matches!(item, Item::QrCode { .. })).count()
}

#[test]
fn receipt_carries_the_sale() {
    let document = render("cnpj-alfanumerico");
    let texts = texts(&document);
    for expected in [
        "MERCADO PENINSULA LTDA",
        "CNPJ: 12.ABC.345/01DE-35   IE: 999999990",
        "Documento Auxiliar da Nota Fiscal de Consumidor Eletrônica",
        "1   14291   ARTIGO DE AMOSTRA",
        "Consulte pela Chave de Acesso em",
        "www.sefaz.es.gov.br/nfce/consulta",
        "3225 1212 ABC3 4501 DE35 6500 1000 0561 0415 8178 5470",
        "CONSUMIDOR CPF: 111.444.777-35",
        "NFC-e nº 000.056.104   Série 1   08/12/2025 10:21:48",
        "Protocolo de autorização: 999999999999990",
        "Data de autorização: 08/12/2025 10:21:49",
        "TEXTO DE AMOSTRA",
    ] {
        assert!(texts.contains(&expected), "{expected}: {texts:#?}");
    }
    assert_eq!(value_of(&texts, "Dinheiro"), Some("136,00"));
    assert_eq!(value_of(&texts, "Valor a Pagar R$"), Some("136,00"));
    assert!(!texts.contains(&"TRIBUTOS MERAMENTE INFORMATIVOS"));
    assert_eq!(qr_codes(&document), 1);
}

#[test]
fn adjustments_and_payments_have_their_own_lines() {
    let document = render("desconto-e-acrescimo");
    let adjusted = texts(&document);
    assert_eq!(value_of(&adjusted, "Frete R$"), Some("7,50"));
    assert_eq!(value_of(&adjusted, "Outras despesas R$"), Some("1,25"));
    assert_eq!(value_of(&adjusted, "Desconto R$"), Some("5,00"));
    assert_eq!(value_of(&adjusted, "Valor a Pagar R$"), Some("139,75"));
    assert_eq!(value_of(&adjusted, "Seguro R$"), None);

    let document = render("varios-pagamentos");
    let paid = texts(&document);
    assert_eq!(value_of(&paid, "Dinheiro"), Some("126,00"));
    assert_eq!(value_of(&paid, "Cartão de Crédito"), Some("15,00"));
    assert_eq!(value_of(&paid, "Vale-troca da loja"), Some("5,00"));
    assert_eq!(value_of(&paid, "Troco R$"), Some("10,00"));
}

#[test]
fn informative_taxes_and_final_total_come_from_the_file() {
    let document = render_edited(&[(
        "</ICMSTot>",
        "</ICMSTot><ISTot><vIS>0.00</vIS></ISTot><IBSCBSTot><gIBS><vIBS>0.14</vIBS></gIBS><gCBS><vCBS>1.22</vCBS></gCBS>\
         <gMono><vIBSMono>2.10</vIBSMono></gMono></IBSCBSTot><vNFTot>137.36</vNFTot>",
    )]);
    let texts = texts(&document);
    assert_eq!(value_of(&texts, "Valor Total R$"), Some("136,00"));
    assert_eq!(value_of(&texts, "Valor a Pagar R$"), Some("137,36"));
    assert_eq!(value_of(&texts, "TRIBUTOS MERAMENTE INFORMATIVOS"), Some("IBS R$"));
    assert_eq!(value_of(&texts, "IBS R$"), Some("0,14"));
    assert_eq!(value_of(&texts, "CBS R$"), Some("1,22"));
    assert_eq!(value_of(&texts, "IBS monofásico R$"), Some("2,10"));
    assert_eq!(value_of(&texts, "IS R$"), None);
}

#[test]
fn payment_names_follow_the_official_table() {
    let name_of = |payment: &str| {
        let document = render_edited(&[("<tPag>01</tPag>", payment)]);
        let texts = texts(&document);
        let title = texts.iter().position(|text| *text == "VALOR PAGO R$").unwrap();
        texts[title + 1].to_owned()
    };
    assert_eq!(name_of("<tPag>05</tPag>"), "Cartão da Loja (Private Label), Crediário Digital, Outros Crediários");
    assert_eq!(name_of("<tPag>18</tPag>"), "TED (Transferência Eletrônica Disponível)");
    assert_eq!(name_of("<tPag>23</tPag>"), "Pagamento Instantâneo (PIX) - Automático");
    assert_eq!(name_of("<tPag>99</tPag><xPag>Permuta</xPag>"), "Permuta");
}

#[test]
fn home_delivery_shows_where_to_deliver() {
    let address = |place: &str| {
        format!("<xLgr>RUA {place}</xLgr><nro>10</nro><xBairro>CENTRO</xBairro><xMun>Colatina</xMun><UF>ES</UF>")
    };
    let registered = format!("<enderDest>{}</enderDest><indIEDest>", address("DO CADASTRO"));
    let other = format!("</dest><entrega>{}</entrega>", address("DA ENTREGA"));
    let presence = ("<indPres>1</indPres>", "<indPres>4</indPres>");
    let expected = |place: &str| format!("Endereço de entrega: RUA {place}, 10 - CENTRO - Colatina - ES");

    let document = render_edited(&[presence, ("<indIEDest>", &registered)]);
    assert!(texts(&document).contains(&expected("DO CADASTRO").as_str()));
    let document = render_edited(&[presence, ("<indIEDest>", &registered), ("</dest>", &other)]);
    assert!(texts(&document).contains(&expected("DA ENTREGA").as_str()));
}

#[test]
fn unusable_files_are_announced() {
    let denied = render_edited(&[("<cStat>100</cStat>", "<cStat>302</cStat>")]);
    assert!(texts(&denied).contains(&"USO DENEGADO – SEM VALOR FISCAL"));

    let protocol = ("<nProt>999999999999990</nProt>", "");
    let unauthorized = render_edited(&[protocol]);
    let unauthorized = texts(&unauthorized);
    assert!(unauthorized.contains(&"SEM PROTOCOLO DE AUTORIZAÇÃO – SEM VALOR FISCAL"));
    assert!(!unauthorized.iter().any(|text| text.contains("de autorização:")));

    let epec = ("<tpEmis>1</tpEmis>", "<dhCont>2025-12-08T09:00:00-03:00</dhCont><tpEmis>4</tpEmis>");
    let epec = render_edited(&[protocol, epec]);
    let epec = texts(&epec);
    assert!(epec.iter().any(|text| text.contains("EPEC regularmente recebido pela administração tributária")));
    assert!(epec.contains(&"Início da contingência: 08/12/2025 09:00:00"));
}

#[test]
fn qr_code_keeps_its_size_and_safe_margin() {
    let document = render("cnpj-alfanumerico");
    let items = &document.pages[0];
    let code = items.iter().find_map(|item| match item {
        Item::QrCode { area, .. } => Some(*area),
        _ => None,
    });
    let code = code.unwrap();
    let margin = 0.1 * (code.width / 0.8);
    assert!(code.width >= 22.0 && margin >= 3.0);
    for item in items {
        if let Item::Text { y, block, .. } = item {
            assert!(y + block.height <= code.y - margin + 0.01 || *y >= code.bottom() + margin - 0.01);
        }
    }
}

#[test]
fn offline_contingency_is_announced_twice_without_protocol() {
    let document = render("contingencia-offline");
    let texts = texts(&document);
    let count = |wanted: &str| texts.iter().filter(|text| **text == wanted).count();
    assert_eq!(count("EMITIDA EM CONTINGÊNCIA"), 2);
    assert_eq!(count("Pendente de autorização"), 2);
    assert!(texts.iter().any(|text| text.ends_with("Via Consumidor")));
    assert!(!texts.iter().any(|text| text.starts_with("Protocolo")));
}

#[test]
fn authorized_contingency_is_not_pending() {
    let document = render_edited(&[("<tpEmis>1</tpEmis>", "<tpEmis>9</tpEmis>")]);
    let texts = texts(&document);
    assert!(texts.contains(&"EMITIDA EM CONTINGÊNCIA"));
    assert!(!texts.contains(&"Pendente de autorização"));
    assert!(texts.iter().any(|text| text.starts_with("Protocolo de autorização: 9")));
}

#[test]
fn special_wording() {
    let warning = "EMITIDA EM AMBIENTE DE HOMOLOGAÇÃO – SEM VALOR FISCAL";
    assert!(texts(&render("homologacao")).contains(&warning));
    assert!(!texts(&render("cnpj-alfanumerico")).contains(&warning));
    assert!(texts(&render("consumidor-estrangeiro")).contains(&"CONSUMIDOR Id. Estrangeiro: PA-AB123456"));

    let xml = std::fs::read_to_string(path("cnpj-alfanumerico")).unwrap();
    let (before, rest) = xml.split_once("<dest>").unwrap();
    let anonymous = format!("{before}{}", rest.split_once("</dest>").unwrap().1);
    let document = parse(&anonymous, &Fonts::new().unwrap()).unwrap();
    assert!(texts(&document).contains(&"CONSUMIDOR NÃO IDENTIFICADO"));
}

#[test]
fn missing_or_oversized_qr_code_takes_no_space() {
    let missing = render("sem-suplementares");
    assert_eq!(qr_codes(&missing), 0);
    assert!(texts(&missing).contains(&"CHAVE DE ACESSO"));

    let xml = std::fs::read_to_string(path("cnpj-alfanumerico")).unwrap();
    let fonts = Fonts::new().unwrap();
    let normal = parse(&xml, &fonts).unwrap();
    let oversized = parse(&xml.replace("</qrCode>", &format!("{}</qrCode>", "x".repeat(3000))), &fonts).unwrap();
    assert_eq!(qr_codes(&oversized), 0);
    assert!(oversized.paper.height < normal.paper.height - 34.0);
}

#[test]
fn long_receipt_continues_with_header_and_column_titles() {
    let document = render("muitos-itens");
    let total = document.pages.len();
    assert!(total > 1);
    assert_eq!(document.paper.height, 297.0);
    let mut items = 0;
    for (index, page) in document.pages.iter().enumerate() {
        let texts = page_texts(page);
        let count = texts.iter().filter(|text| text.contains("   ARTIGO DE AMOSTRA")).count();
        let titles = texts.iter().filter(|text| text.contains("CÓDIGO")).count();
        assert_eq!(titles, usize::from(count > 0));
        assert!(texts.contains(&"MERCADO PENINSULA LTDA"));
        assert!(texts.contains(&format!("Folha {}/{total}", index + 1).as_str()));
        items += count;
    }
    assert_eq!(items, 120);
}

#[test]
fn everything_stays_inside_the_paper() {
    for name in SAMPLES {
        let document = render(name);
        let paper = document.paper;
        assert_eq!(paper.width, 80.0);
        assert!(paper.height <= 297.0);
        for item in document.pages.iter().flatten() {
            let (left, top, right, bottom) = match item {
                Item::Bar(area) | Item::Barcode { area, .. } | Item::QrCode { area, .. } => {
                    (area.x, area.y, area.right(), area.bottom())
                }
                Item::Text { x, y, block, .. } => (*x, *y, x + block.width, y + block.height),
            };
            assert!(left >= 2.0 && top >= 2.0 && right <= 78.0 && bottom <= paper.height, "{name}");
        }
    }
}

#[test]
fn every_payment_stays_on_the_paper() {
    let payment = "<detPag><tPag>17</tPag><vPag>10.00</vPag></detPag>";
    let document = render_edited(&[("</pag>", &format!("{}</pag>", payment.repeat(99)))]);
    let bottom = document.content.bottom();
    let visible = document.pages.iter().flatten().filter(|item| {
        matches!(item, Item::Text { y, block, content, .. } if content.contains("(PIX) - Dinâmico") && y + block.height <= bottom + 0.01)
    });
    assert_eq!(visible.count(), 99);
}

#[test]
fn authorization_time_uses_the_zone_of_the_issuer() {
    let xml = std::fs::read_to_string(path("cnpj-alfanumerico")).unwrap();
    let between = |tag: &str| {
        let start = xml.find(&format!("<{tag}>")).unwrap() + tag.len() + 2;
        xml[start..start + 25].to_owned()
    };
    let document = render_edited(&[
        (&between("dhEmi"), "2026-12-08T10:21:48-04:00"),
        (&between("dhRecbto"), "2026-12-08T11:21:49-03:00"),
    ]);
    assert!(texts(&document).contains(&"Data de autorização: 08/12/2026 10:21:49"));
}

#[test]
fn payments_of_layout_3_10_are_listed() {
    let old = "<pag><tPag>01</tPag><vPag>100.00</vPag></pag><pag><tPag>03</tPag><vPag>36.00</vPag></pag><infAdic>";
    let document = render_edited(&[
        ("<pag><detPag><indPag>0</indPag><tPag>01</tPag><vPag>136.00</vPag></detPag></pag>", ""),
        ("<infAdic>", old),
    ]);
    let paid = texts(&document);
    assert_eq!(value_of(&paid, "Dinheiro"), Some("100,00"));
    assert_eq!(value_of(&paid, "Cartão de Crédito"), Some("36,00"));
    assert_eq!(value_of(&paid, "Troco R$"), None);
}

#[test]
fn change_is_printed_whenever_the_file_states_it() {
    let document = render_edited(&[("</pag>", "<vTroco>0.00</vTroco></pag>")]);
    assert_eq!(value_of(&texts(&document), "Troco R$"), Some("0,00"));
    assert_eq!(value_of(&texts(&render("cnpj-alfanumerico")), "Troco R$"), None);
}

#[test]
fn denial_is_not_called_authorization() {
    let denied = ("<cStat>100</cStat>", "<cStat>302</cStat>");
    let document = render_edited(&[denied]);
    let production = texts(&document);
    assert!(production.contains(&"Protocolo de denegação: 999999999999990"));
    assert!(production.contains(&"Data de denegação: 08/12/2025 10:21:49"));
    assert!(!production.iter().any(|text| text.contains("de autorização:")));

    let document = render_edited(&[denied, ("<tpAmb>1</tpAmb>", "<tpAmb>2</tpAmb>")]);
    let test = texts(&document);
    let sentence = "EMITIDA EM AMBIENTE DE HOMOLOGAÇÃO – SEM VALOR FISCAL";
    assert_eq!(value_of(&test, sentence), Some("USO DENEGADO"));
}

#[test]
fn only_exempted_tax_deducted_from_the_total_is_shown() {
    let exempted = |indicators: &[&str]| {
        let xml = std::fs::read_to_string(path("cnpj-alfanumerico")).unwrap();
        let (before, rest) = xml.split_once("<det ").unwrap();
        let (item, after) = rest.split_once("</det>").unwrap();
        let (head, tail) = item.split_once("<ICMSSN102>").unwrap();
        let tail = tail.split_once("</ICMSSN102>").unwrap().1;
        let items: String = indicators
            .iter()
            .map(|indicator| {
                let tax =
                    format!("<ICMS40><orig>0</orig><CST>40</CST><vICMSDeson>16.35</vICMSDeson>{indicator}</ICMS40>");
                format!("<det {head}{tax}{tail}</det>")
            })
            .collect();
        let document = parse(&format!("{before}{items}{after}"), &Fonts::new().unwrap()).unwrap();
        value_of(&texts(&document), "ICMS desonerado R$").map(str::to_owned)
    };
    let (deducted, kept) = ("<indDeduzDeson>1</indDeduzDeson>", "<indDeduzDeson>0</indDeduzDeson>");
    assert_eq!(exempted(&[deducted, deducted, kept, ""]).as_deref(), Some("32,70"));
    assert_eq!(exempted(&[kept, ""]), None);
}

#[test]
fn page_numbers_are_part_of_the_printed_content() {
    let document = render("muitos-itens");
    let bottom = document.content.bottom();
    assert!(bottom <= document.paper.height);
    let folios = document.pages.iter().flatten().filter(|item| {
        matches!(item, Item::Text { y, block, content, .. } if content.starts_with("Folha ") && y + block.height <= bottom)
    });
    assert_eq!(folios.count(), document.pages.len());
}

#[test]
fn simplified_invoice_uses_the_receipt_layout_with_its_own_wording() {
    let model = ("<mod>65</mod>", "<mod>55</mod>");
    let simplified = ("<tpImp>4</tpImp>", "<tpImp>6</tpImp>");
    let document = render_edited(&[model, simplified, ("</pag>", "<vTroco>4.00</vTroco></pag>")]);
    let sale = texts(&document);
    assert_eq!(document.paper.width, 80.0);
    assert_eq!(qr_codes(&document), 1);
    assert_eq!(document.title, "NF-e 000.056.104 - MERCADO PENINSULA LTDA");
    assert!(sale.contains(&"DANFE Simplificado Tipo 2"));
    assert!(sale.contains(&"NF-e nº 000.056.104   Série 1   08/12/2025 10:21:48"));
    assert!(sale.contains(&"www.sefaz.es.gov.br/nfce/consulta"));
    assert_eq!(value_of(&sale, "Troco R$"), Some("4,00"));
    assert!(!sale.iter().any(|text| text.contains("NFC-e") || text.contains("Consumidor Eletrônica")));

    let ordinary = render_edited(&[model, ("<tpImp>4</tpImp>", "<tpImp>1</tpImp>")]);
    assert_eq!(ordinary.paper.width, 210.0);
    assert!(!texts(&ordinary).contains(&"DANFE Simplificado Tipo 2"));
}

#[test]
fn simplified_invoice_announces_every_contingency() {
    for emission in ["2", "4", "5", "9"] {
        let document = render_edited(&[
            ("<mod>65</mod>", "<mod>55</mod>"),
            ("<tpImp>4</tpImp>", "<tpImp>6</tpImp>"),
            ("<tpEmis>1</tpEmis>", &format!("<tpEmis>{emission}</tpEmis>")),
            ("infProt>", "semProt>"),
        ]);
        let texts = texts(&document);
        assert_eq!(texts.iter().filter(|text| **text == "Pendente de autorização").count(), 2, "{emission}");
        assert!(!texts.iter().any(|text| text.contains("NFC-e")));
        assert_eq!(texts.iter().any(|text| text.starts_with("DANFE impresso em contingência – EPEC")), emission == "4");
    }
}

#[test]
fn missing_qr_code_is_announced() {
    let notice = "QR CODE AUSENTE NO XML";
    assert!(texts(&render("sem-suplementares")).contains(&notice));
    assert!(!texts(&render("cnpj-alfanumerico")).contains(&notice));

    let xml = std::fs::read_to_string(path("sem-suplementares")).unwrap();
    let simplified = xml.replace("<mod>65</mod>", "<mod>55</mod>").replace("<tpImp>4</tpImp>", "<tpImp>6</tpImp>");
    let document = parse(&simplified, &Fonts::new().unwrap()).unwrap();
    assert!(texts(&document).contains(&"DANFE Simplificado Tipo 2"));
    assert!(texts(&document).contains(&notice));
}

#[test]
fn missing_epec_protocol_is_announced() {
    let notice = "Protocolo do EPEC: NÃO CONSTA NO XML – INFORMAR O PROTOCOLO DO EPEC";
    let epec = ("<tpEmis>1</tpEmis>", "<tpEmis>4</tpEmis>");
    let pending = render_edited(&[epec, ("<nProt>999999999999990</nProt>", "")]);
    assert!(texts(&pending).contains(&notice));
    assert!(!texts(&render_edited(&[epec])).contains(&notice));
}

#[test]
fn key_comes_from_the_protocol_when_the_identifier_is_unusable() {
    let key = "3225 1212 ABC3 4501 DE35 6500 1000 0561 0415 8178 5470";
    let identifier = "Id=\"NFe32251212ABC34501DE35650010000561041581785470\"";
    for replacement in ["", "Id=\"NFe3225121\""] {
        let document = render_edited(&[(identifier, replacement)]);
        assert!(texts(&document).contains(&key));
        assert!(!texts(&document).iter().any(|text| text.contains("PROTOCOLO DE OUTRO DOCUMENTO")));
    }
    let protocol_key = ("<chNFe>32251212ABC34501DE35650010000561041581785470</chNFe>", "");
    let document = render_edited(&[(identifier, "Id=\"NFe3225121\""), protocol_key]);
    assert!(texts(&document).contains(&"NFe3225121"));
}

#[test]
fn answered_contingency_is_not_pending() {
    let offline = ("<tpEmis>1</tpEmis>", "<tpEmis>9</tpEmis>");
    let unnumbered = ("<nProt>999999999999990</nProt>", "");
    for (status, notice) in [
        ("<cStat>204</cStat>", "SEM PROTOCOLO DE AUTORIZAÇÃO – SEM VALOR FISCAL"),
        ("<cStat>302</cStat>", "USO DENEGADO – SEM VALOR FISCAL"),
    ] {
        let document = render_edited(&[offline, unnumbered, ("<cStat>100</cStat>", status)]);
        let texts = texts(&document);
        assert_eq!(texts.iter().filter(|text| **text == "EMITIDA EM CONTINGÊNCIA").count(), 2);
        assert!(!texts.contains(&"Pendente de autorização"));
        assert!(texts.contains(&notice));
    }
}

#[test]
fn issuer_without_state_registration_has_no_empty_label() {
    let document = render_edited(&[("<IE>999999990</IE>", "")]);
    assert!(texts(&document).contains(&"CNPJ: 12.ABC.345/01DE-35"));
}

#[test]
fn consumer_known_only_by_name_is_not_called_unidentified() {
    let xml = std::fs::read_to_string(path("consumidor-estrangeiro")).unwrap();
    let unnumbered = xml.replace("<idEstrangeiro>PA-AB123456</idEstrangeiro>", "<idEstrangeiro/>");
    let document = parse(&unnumbered, &Fonts::new().unwrap()).unwrap();
    let texts = texts(&document);
    assert!(texts.contains(&"CONSUMIDOR: CARLOS EDUARDO RAMOS"));
    assert!(!texts.contains(&"CONSUMIDOR NÃO IDENTIFICADO"));
    assert!(!texts.contains(&"CARLOS EDUARDO RAMOS"));
}

#[test]
fn universal_time_is_printed_in_the_local_time_of_the_issuer() {
    for (state, issued, authorized) in [
        ("32", "30/09/2026 22:20:00", "30/09/2026 22:20:05"),
        ("13", "30/09/2026 21:20:00", "30/09/2026 21:20:05"),
        ("12", "30/09/2026 20:20:00", "30/09/2026 20:20:05"),
    ] {
        for zone in ["+00:00", "Z"] {
            let document = render_edited(&[
                ("<cUF>32</cUF>", &format!("<cUF>{state}</cUF>")),
                ("<dhEmi>2025-12-08T10:21:48-03:00", &format!("<dhEmi>2026-10-01T01:20:00{zone}")),
                ("<dhRecbto>2025-12-08T10:21:49-03:00", "<dhRecbto>2026-09-30T22:20:05-03:00"),
            ]);
            let texts = texts(&document);
            assert!(texts.iter().any(|text| text.ends_with(issued)), "{state}{zone}: {texts:#?}");
            assert!(texts.contains(&format!("Data de autorização: {authorized}").as_str()));
        }
    }
}

#[test]
fn universal_time_follows_the_summer_time_stated_by_the_authorizer() {
    for (state, received, issued, authorized) in [
        ("35", "2018-12-10T00:30:05-02:00", "10/12/2018 00:30:00", "10/12/2018 00:30:05"),
        ("29", "2018-12-10T00:30:05-02:00", "09/12/2018 23:30:00", "09/12/2018 23:30:05"),
        ("51", "2018-12-09T23:30:05-03:00", "09/12/2018 23:30:00", "09/12/2018 23:30:05"),
        ("51", "2018-12-10T00:30:05-02:00", "09/12/2018 23:30:00", "09/12/2018 23:30:05"),
        ("51", "2025-12-09T23:30:05-03:00", "09/12/2025 22:30:00", "09/12/2025 22:30:05"),
        ("13", "2018-12-10T00:30:05-02:00", "09/12/2018 22:30:00", "09/12/2018 22:30:05"),
    ] {
        let document = render_edited(&[
            ("<cUF>32</cUF>", &format!("<cUF>{state}</cUF>")),
            ("<dhEmi>2025-12-08T10:21:48-03:00", &format!("<dhEmi>{}-12-10T02:30:00+00:00", &received[..4])),
            ("<dhRecbto>2025-12-08T10:21:49-03:00", &format!("<dhRecbto>{received}")),
        ]);
        let texts = texts(&document);
        assert!(texts.iter().any(|text| text.ends_with(issued)), "{state} {received}: {texts:#?}");
        assert!(texts.contains(&format!("Data de autorização: {authorized}").as_str()), "{state} {received}");
    }
}

#[test]
fn missing_key_is_announced() {
    let notice = "CHAVE DE ACESSO AUSENTE NO XML";
    let identifier = ("Id=\"NFe32251212ABC34501DE35650010000561041581785470\"", "");
    let protocol_key = ("<chNFe>32251212ABC34501DE35650010000561041581785470</chNFe>", "");
    assert!(texts(&render_edited(&[identifier, protocol_key])).contains(&notice));
    assert!(texts(&render_edited(&[identifier, ("infProt>", "semProt>")])).contains(&notice));
    assert!(!texts(&render_edited(&[identifier])).contains(&notice));
}

#[test]
fn items_show_the_commercial_quantity_and_price() {
    let document = render_edited(&[
        ("<uCom>UN</uCom><qCom>1.0000</qCom>", "<uCom>CX</uCom><qCom>3.0000</qCom>"),
        ("<vUnCom>136.0000000000</vUnCom><vProd>136.00</vProd>", "<vUnCom>41.2575</vUnCom><vProd>123.77</vProd>"),
        ("<uTrib>UN</uTrib><qTrib>1.0000</qTrib>", "<uTrib>GF</uTrib><qTrib>36.0000</qTrib>"),
        ("<vUnTrib>136.0000000000</vUnTrib>", "<vUnTrib>3.4381</vUnTrib>"),
    ]);
    let texts = texts(&document);
    assert_eq!(value_of(&texts, "1   14291   ARTIGO DE AMOSTRA"), Some("      3   CX   ×   41,2575"));
    assert_eq!(value_of(&texts, "      3   CX   ×   41,2575"), Some("123,77"));
    assert!(!texts.iter().any(|text| text.contains("GF") || text.contains("3,4381")));
}
