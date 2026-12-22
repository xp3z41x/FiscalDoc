use fiscaldoc::canvas::{Document, Item};
use fiscaldoc::documents::{open, parse};
use fiscaldoc::text::Fonts;
use std::path::Path;

const TEST_NOTICE: &str = "EMITIDO EM AMBIENTE DE HOMOLOGAÇÃO – SEM VALOR FISCAL";

const REJECTED: &str = "EVENTO REJEITADO PELA SEFAZ – NÃO REGISTRADO";
const UNPROVEN: &str = "SEM COMPROVAÇÃO DE REGISTRO DO EVENTO NA SEFAZ";
const FOREIGN: &str = "A RESPOSTA DA SEFAZ REFERE-SE A OUTRO EVENTO – SEM COMPROVAÇÃO DE REGISTRO";

fn sample(name: &str) -> Document {
    open(&Path::new("tests/samples").join(name), &Fonts::new().unwrap()).unwrap()
}

fn correction_letter() -> String {
    std::fs::read_to_string("tests/samples/evento-nfe-cce.xml").unwrap()
}

fn split_response(xml: &str) -> (String, String, String) {
    let start = xml.find("<retEvento").unwrap();
    let end = xml.find("</procEventoNFe>").unwrap();
    (xml[..start].to_owned(), xml[start..end].to_owned(), xml[end..].to_owned())
}

fn event_with(namespace: &str, root: &str, code: &str, details: &str) -> Document {
    let xml = format!(
        "<{root} xmlns='http://www.portalfiscal.inf.br/{namespace}'><infEvento><tpAmb>1</tpAmb>\
        <tpEvento>{code}</tpEvento><detEvento>{details}</detEvento></infEvento></{root}>"
    );
    parse(&xml, &Fonts::new().unwrap()).unwrap()
}

fn shown(document: &Document) -> String {
    document.pages.iter().flat_map(|page| texts(page)).collect::<Vec<_>>().join("\n")
}

fn texts(items: &[Item]) -> Vec<&str> {
    items
        .iter()
        .filter_map(|item| match item {
            Item::Text { content, .. } => Some(content.as_str()),
            _ => None,
        })
        .collect()
}

fn assert_shows(document: &Document, expected: &[&str]) {
    let shown: Vec<&str> = document.pages.iter().flat_map(|page| texts(page)).collect();
    for text in expected {
        assert!(shown.contains(text), "{text:?} ausente em {shown:?}");
    }
}

fn assert_inside_content(document: &Document) {
    let content = document.content;
    for item in document.pages.iter().flatten() {
        let (x, y, right, bottom) = match item {
            Item::Bar(area) | Item::Barcode { area, .. } | Item::QrCode { area, .. } => {
                (area.x, area.y, area.right(), area.bottom())
            }
            Item::Text { x, y, block, .. } => (*x, *y, x + block.width, y + block.height),
        };
        assert!(x >= content.x - 0.2 && y >= content.y - 0.2, "{x} {y}");
        assert!(right <= content.right() + 0.2 && bottom <= content.bottom() + 0.2, "{right} {bottom}");
    }
}

#[test]
fn cancellation_shows_reference_author_and_registration() {
    let document = sample("evento-nfe-cancelamento.xml");
    assert_eq!(document.title, "Cancelamento - NF-e 000.039.168");
    assert_shows(
        &document,
        &[
            "Evento de Nota Fiscal Eletrônica (NF-e)",
            "4126 0911 2223 3300 0181 5500 2000 0391 6811 5203 4112",
            "110111",
            "18/09/2026 16:10:00",
            "11.222.333/0001-81",
            "Produção",
            "JUSTIFICATIVA",
            "18/09/2026 16:10:22",
            "135",
        ],
    );
    assert_inside_content(&document);
}

#[test]
fn correction_letter_prints_its_legal_text() {
    let document = sample("evento-nfe-cce.xml");
    let page = texts(&document.pages[0]).join(" ");
    assert!(page.contains("A Carta de Correcao e disciplinada pelo paragrafo 1o-A do art. 7o do Convenio S/N"));
    assert!(page.contains("III - a data de emissao ou de saida."));
    assert!(!page.contains(TEST_NOTICE));
    assert!(page.contains("sem modelo oficial. Não substitui o arquivo XML do evento."));
}

#[test]
fn grouped_details_get_readable_labels() {
    let document = sample("evento-cte-entrega.xml");
    assert_shows(
        &document,
        &["Data e hora da entrega", "16/09/2026 11:40:00", "12345678909", "MARCOS ANTONIO DIAS", "Latitude"],
    );
}

#[test]
fn waybill_corrections_become_a_table() {
    let xml = r#"<eventoCTe xmlns="http://www.portalfiscal.inf.br/cte"><infEvento><tpAmb>1</tpAmb>
        <tpEvento>110110</tpEvento><detEvento><evCCeCTe><descEvento>Carta de Correcao</descEvento>
        <infCorrecao><grupoAlterado>infQ</grupoAlterado><campoAlterado>qCarga</campoAlterado>
        <valorAlterado>1500.0000</valorAlterado><nroItemAlterado>2</nroItemAlterado></infCorrecao>
        <infCorrecao><grupoAlterado>compl</grupoAlterado><campoAlterado>xObs</campoAlterado>
        <valorAlterado>doca 7</valorAlterado></infCorrecao></evCCeCTe></detEvento></infEvento></eventoCTe>"#;
    let document = parse(xml, &Fonts::new().unwrap()).unwrap();
    assert_shows(&document, &["NOVO VALOR", "infQ", "qCarga", "1500.0000", "compl", "xObs", "doca 7"]);
}

#[test]
fn missing_response_is_stated() {
    let (event, _, end) = split_response(&correction_letter());
    let document = parse(&format!("{event}{end}"), &Fonts::new().unwrap()).unwrap();
    assert_shows(
        &document,
        &[
            UNPROVEN,
            "Este arquivo não contém a resposta da SEFAZ. Não há nele comprovação de que o evento foi registrado.",
        ],
    );
}

#[test]
fn only_registered_statuses_escape_the_rejection_notice() {
    let fonts = Fonts::new().unwrap();
    for status in ["134", "135", "136", "155"] {
        let xml = correction_letter().replace("<cStat>135", &format!("<cStat>{status}"));
        let page = shown(&parse(&xml, &fonts).unwrap());
        assert!(!page.contains(REJECTED) && !page.contains(UNPROVEN), "{status}");
    }
    let xml = correction_letter()
        .replace("<cStat>135", "<cStat>1190")
        .replace("<xMotivo>TEXTO DE AMOSTRA", "<xMotivo>Rejeição: motivo de amostra");
    assert_shows(&parse(&xml, &fonts).unwrap(), &[REJECTED, "1190", "Rejeição: motivo de amostra"]);
}

#[test]
fn batch_response_registers_through_its_event_only() {
    let fonts = Fonts::new().unwrap();
    let (event, response, end) = split_response(&correction_letter());
    let batch = |content: &str| {
        let xml = format!("{event}<retEnvEvento><cStat>128</cStat>{content}</retEnvEvento>{end}");
        parse(&xml, &fonts).unwrap()
    };
    assert_shows(&batch(&response), &["18/09/2026 14:32:41", "135"]);
    assert!(!shown(&batch(&response)).contains(UNPROVEN));
    assert_shows(&batch(""), &[UNPROVEN]);
}

#[test]
fn seventeen_digit_protocol_is_printed_whole() {
    let xml = correction_letter().replace("999999999999990", "99999999999999017");
    assert_shows(&parse(&xml, &Fonts::new().unwrap()).unwrap(), &["99999999999999017"]);
}

#[test]
fn missing_descriptions_follow_the_document_family() {
    let fonts = Fonts::new().unwrap();
    let title = |namespace: &str, root: &str, key: &str, code: &str| {
        let xml = format!(
            "<{root} xmlns='http://www.portalfiscal.inf.br/{namespace}'><infEvento><{key}/>\
            <tpEvento>{code}</tpEvento></infEvento></{root}>"
        );
        parse(&xml, &fonts).unwrap().title
    };
    assert_eq!(title("nfe", "evento", "chNFe", "110112"), "Cancelamento por substituição - NF-e");
    assert_eq!(title("mdfe", "eventoMDFe", "chMDFe", "110112"), "Encerramento - MDF-e");
    assert_eq!(title("cte", "eventoCTe", "chCTe", "211110"), "Apropriação Crédito Presumido - CT-e");
    assert_eq!(title("nfe", "evento", "chNFe", "211110"), "Evento 211110 - NF-e");
}

#[test]
fn tax_reform_details_keep_their_tax_and_rate() {
    let xml = r#"<evento xmlns="http://www.portalfiscal.inf.br/nfe"><infEvento><tpAmb>1</tpAmb>
        <tpEvento>211110</tpEvento><detEvento versao="1.00"><descEvento>Solicitação</descEvento>
        <gCredPresOper nItem="3"><vBCCredPres>1000.00</vBCCredPres><gIBSCredPres><pCredPres>0.0500</pCredPres>
        <vCredPres>0.50</vCredPres></gIBSCredPres><gCBSCredPres><pCredPres>0.8375</pCredPres></gCBSCredPres>
        </gCredPresOper></detEvento></infEvento></evento>"#;
    let document = parse(xml, &Fonts::new().unwrap()).unwrap();
    assert_shows(
        &document,
        &["Item", "3", "1.000,00", "IBS - Percentual do crédito presumido", "0,05", "0,50", "0,8375"],
    );
}

#[test]
fn long_correction_continues_with_notice_and_page_number() {
    let sentences: String = (1..=400).map(|n| format!("Trecho{n} corrige os dados do transportador; ")).collect();
    let correction = sentences.repeat(2);
    let xml = correction_letter()
        .replace("<xCorrecao>TEXTO DE AMOSTRA", &format!("<xCorrecao>{correction}"))
        .replace("<tpAmb>1", "<tpAmb>2");
    let document = parse(&xml, &Fonts::new().unwrap()).unwrap();
    let total = document.pages.len();
    assert!(total > 1);
    for (index, page) in document.pages.iter().enumerate() {
        let shown = texts(page);
        assert!(shown.contains(&TEST_NOTICE));
        assert!(shown.contains(&format!("FOLHA {}/{total}", index + 1).as_str()));
    }
    let shown = document.pages.iter().flat_map(|page| texts(page)).collect::<Vec<_>>().join(" ");
    assert_eq!(shown.matches("Trecho").count(), 800);
    assert_inside_content(&document);
}

#[test]
fn epec_totals_belong_to_the_invoice() {
    let document = event_with(
        "nfe",
        "evento",
        "110140",
        "<descEvento>EPEC</descEvento><dest><UF>SP</UF><IE>123</IE><vNF>1500.00</vNF><vICMS>270.00</vICMS>\
        <vST>35.00</vST></dest>",
    );
    assert_shows(
        &document,
        &["Destinatário - Inscrição estadual", "Valor da nota", "Valor do ICMS", "Valor do ICMS ST", "1.500,00"],
    );
    assert!(!shown(&document).contains("Destinatário - Valor"));
}

#[test]
fn loss_in_transit_groups_its_referenced_key() {
    let document = event_with(
        "nfe",
        "evento",
        "112130",
        "<dPerda>2027-02-03</dPerda><gPerecimento nItem='1'><vIS>12.50</vIS><gEstornoCred>\
        <refNFe>41260911222333000181550020000391671152034107</refNFe></gEstornoCred></gPerecimento>",
    );
    assert_shows(
        &document,
        &[
            "Data da ocorrência",
            "03/02/2027",
            "Valor do IS",
            "12,50",
            "Chave da NF-e referenciada",
            "4126 0911 2223 3300 0181 5500 2000 0391 6711 5203 4107",
        ],
    );
}

#[test]
fn consortium_shares_keep_their_occurrence_number() {
    let document = event_with(
        "nfe",
        "evento",
        "211180",
        "<gPercParticipacao nOcor='17'><cUFEnteGov>41</cUFEnteGov><pParticipacao>60.0000</pParticipacao>\
        </gPercParticipacao><gPercParticipacao nOcor='18'><cUniao>91</cUniao><pParticipacao>40.0000</pParticipacao>\
        </gPercParticipacao>",
    );
    assert_shows(
        &document,
        &["Número da ocorrência", "17", "18", "Código da UF do ente público", "Código da União", "60,00"],
    );
}

#[test]
fn waybill_epec_fields_get_readable_labels() {
    let document = event_with(
        "cte",
        "eventoCTe",
        "110113",
        "<evEPECCTe><toma4><toma>4</toma><UF>SP</UF></toma4><modal>01</modal><tpCTe>0</tpCTe></evEPECCTe>",
    );
    assert_shows(&document, &["Tomador - Tipo de tomador", "Modal", "01", "Tipo do CT-e"]);
}

#[test]
fn tax_reform_event_tags_are_never_printed_raw() {
    let tags = "CST CSTReg cClassTrib cClassTribReg cMunEnteGov cUFEnteGov cUniao dPerda indInternalizacao \
        pAliqEfetIBSMun pAliqEfetIBSUF pAliqEfetRegCBS pAliqEfetRegIBSMun pAliqEfetRegIBSUF pParticipacao refNFe vIS \
        vTribIBSMun vTribIBSUF vTribRegCBS vTribRegIBSMun vTribRegIBSUF vRBSNitem tpRBSN pIBSSN vIBSSN pCBSSN vCBSSN \
        vIBSPendSusp vCBSPendSusp vRBSNtot vIBSSNtot vIBSSNtotPendSusp vCBSSNtot vCBSSNtotPendSusp";
    let details: String = tags.split_whitespace().map(|tag| format!("<{tag}>1</{tag}>")).collect();
    let document = event_with("nfe", "evento", "412140", &format!("{details}<semRotulo>1</semRotulo>"));
    let page = shown(&document);
    for tag in tags.split_whitespace() {
        assert!(!page.lines().any(|line| line == tag), "{tag}");
    }
    assert_shows(&document, &["semRotulo"]);
}

#[test]
fn batch_with_several_results_uses_the_one_of_this_event() {
    let fonts = Fonts::new().unwrap();
    let (event, own, end) = split_response(&correction_letter());
    let rejected = |reply: &str| reply.replace("<cStat>135", "<cStat>573");
    let of_other_key = |reply: &str| reply.replace("0391671152034107", "0391681152034112");
    let page = |replies: [&str; 2]| {
        let [first, second] = replies;
        let xml = format!("{event}<retEnvEvento><cStat>128</cStat>{first}{second}</retEnvEvento>{end}");
        shown(&parse(&xml, &fonts).unwrap())
    };

    let registered = page([&rejected(&of_other_key(&own)), &own]);
    assert!(registered.contains("999999999999990") && !registered.contains(REJECTED));
    assert!(page([&of_other_key(&own), &rejected(&own)]).contains(REJECTED));

    let other_type = own.replace("<tpEvento>110110", "<tpEvento>110111");
    assert!(page([&other_type, &rejected(&own)]).contains(REJECTED));
    let other_sequence = own.replace("<nSeqEvento>1<", "<nSeqEvento>2<");
    assert!(page([&other_sequence, &rejected(&own)]).contains(REJECTED));
    let without_sequence = own.replace("<nSeqEvento>1</nSeqEvento>", "");
    assert!(!page([&other_type, &without_sequence]).contains(UNPROVEN));

    let unmatched = page([&of_other_key(&own), &other_type]);
    assert!(unmatched.contains(UNPROVEN) && !unmatched.contains("999999999999990"));
}

#[test]
fn response_of_another_event_proves_nothing() {
    let fonts = Fonts::new().unwrap();
    let (event, own, end) = split_response(&correction_letter());
    let page = |reply: String| shown(&parse(&format!("{event}{reply}{end}"), &fonts).unwrap());

    for (stated, other) in [
        ("0391671152034107", "0391681152034112"),
        ("<tpEvento>110110", "<tpEvento>110111"),
        ("<nSeqEvento>1<", "<nSeqEvento>7<"),
        ("<tpAmb>1", "<tpAmb>2"),
    ] {
        for status in ["135", "573"] {
            let page = page(own.replace(stated, other).replace("<cStat>135", &format!("<cStat>{status}")));
            assert!(page.contains(FOREIGN) && !page.contains(REJECTED), "{other} {status}");
        }
    }
    for (stated, equivalent) in [
        ("<nSeqEvento>1<", "<nSeqEvento>01<"),
        ("<nSeqEvento>1</nSeqEvento>", ""),
        ("<tpEvento>110110</tpEvento>", ""),
        ("<tpAmb>1</tpAmb>", ""),
        ("<chNFe>41260911222333000181550020000391671152034107</chNFe>", ""),
    ] {
        assert!(!page(own.replace(stated, equivalent)).contains(FOREIGN), "{stated}");
    }
}

#[test]
fn response_of_another_event_does_not_name_this_one() {
    let xml = correction_letter()
        .replace("<descEvento>Carta de Correcao</descEvento>", "")
        .replace("<tpEvento>110110</tpEvento><xEvento>Carta de Correcao", "<tpEvento>110111</tpEvento><xEvento>Outro");
    assert_eq!(parse(&xml, &Fonts::new().unwrap()).unwrap().title, "Carta de Correção - NF-e 000.039.167");
}

#[test]
fn response_time_follows_the_zone_of_the_event() {
    let xml = correction_letter().replace("2026-09-18T14:32:41-03:00", "2026-09-18T13:32:41-04:00");
    assert_shows(&parse(&xml, &Fonts::new().unwrap()).unwrap(), &["18/09/2026 14:32:05", "18/09/2026 14:32:41"]);
}

#[test]
fn invoice_issued_by_the_tax_office_says_so() {
    let own = "41260911222333000181550020000391671152034107";
    let xml = correction_letter().replace(own, "41260911222333000181558900000391671152034107");
    assert_shows(&parse(&xml, &Fonts::new().unwrap()).unwrap(), &["890", "NF-e avulsa"]);
}

#[test]
fn payer_of_an_old_waybill_epec_is_named() {
    let details = "<evEPECCTe><toma04><toma>4</toma><UF>SP</UF><CNPJ>12222333000144</CNPJ></toma04></evEPECCTe>";
    let document = event_with("cte", "eventoCTe", "110113", details);
    assert_shows(&document, &["Tomador - Tipo de tomador", "Tomador - UF", "Tomador - CNPJ"]);
}

#[test]
fn old_cancellation_shows_its_request_and_registration() {
    let document = sample("evento-nfe-cancelamento-antigo.xml");
    assert_eq!(document.title, "Cancelamento - NF-e 000.001.234");
    assert_shows(
        &document,
        &[
            "4111 0911 2223 3300 0181 5500 1000 0012 3410 0001 2341",
            "999999999999990",
            "Produção",
            "2.00",
            "TEXTO DE AMOSTRA DA JUSTIFICATIVA",
            "999999999999991",
            "19/09/2011 09:15:30",
            "101",
            "Cancelamento de NF-e homologado",
        ],
    );
    let page = shown(&document);
    for absent in ["110111", "CÓDIGO", "CANCELAR", REJECTED, UNPROVEN, FOREIGN] {
        assert!(!page.contains(absent), "{absent}");
    }
    assert_inside_content(&document);
}

#[test]
fn old_cancellation_covers_waybills_refusals_and_bare_requests() {
    let fonts = Fonts::new().unwrap();
    let invoice = std::fs::read_to_string("tests/samples/evento-nfe-cancelamento-antigo.xml").unwrap();
    let waybill = invoice
        .replace("NFe", "CTe")
        .replace("fiscal.inf.br/nfe", "fiscal.inf.br/cte")
        .replace("41110911222333000181550", "41110911222333000181570");
    let document = parse(&waybill, &fonts).unwrap();
    assert_eq!(document.title, "Cancelamento - CT-e 000.001.234");
    assert!(!shown(&document).contains(UNPROVEN) && !shown(&document).contains(REJECTED));

    let page = |xml: &str| shown(&parse(xml, &fonts).unwrap());
    assert!(!page(&invoice.replace("<cStat>101", "<cStat>151")).contains(REJECTED));
    assert!(page(&invoice.replace("<cStat>101", "<cStat>220")).contains(REJECTED));
    let (request, reply) = invoice.split_once("<retCancNFe").unwrap();
    let other_reply = reply.replace("0012341000012341", "0012351000012341");
    assert!(page(&format!("{request}<retCancNFe{other_reply}")).contains(FOREIGN));
    assert!(page(&format!("{request}</procCancNFe>")).contains(UNPROVEN));
    let start = request.find("<cancNFe").unwrap();
    let bare = request[start..].replacen("<cancNFe", "<cancNFe xmlns='http://www.portalfiscal.inf.br/nfe'", 1);
    assert!(page(&bare).contains(UNPROVEN));
}

#[test]
fn samples_agree_with_themselves() {
    let mut checked = 0;
    for entry in std::fs::read_dir("tests/samples").unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_str().unwrap().to_owned();
        if !name.starts_with("evento-") && !["nfe-homologacao.xml", "nfce-homologacao.xml"].contains(&&*name) {
            continue;
        }
        let xml = std::fs::read_to_string(&path).unwrap();
        let tree = roxmltree::Document::parse(&xml).unwrap();
        let values = |tag: &str| -> Vec<&str> {
            tree.descendants().filter(|node| node.tag_name().name() == tag).filter_map(|node| node.text()).collect()
        };
        for tag in ["tpAmb", "tpEvento", "nSeqEvento", "chNFe", "chCTe"] {
            assert!(values(tag).windows(2).all(|pair| pair[0] == pair[1]), "{name} {tag}");
        }
        if let Some(event) = tree.descendants().find(|node| node.tag_name().name() == "infEvento") {
            let key = [values("chNFe"), values("chCTe")].concat()[0];
            let sequence = values("nSeqEvento")[0];
            let width = if values("chCTe").is_empty() { 2 } else { 3 };
            let expected = format!("ID{}{key}{sequence:0>width$}", values("tpEvento")[0]);
            assert_eq!(event.attribute("Id"), Some(&*expected), "{name}");
        }
        checked += 1;
    }
    assert!(checked >= 6);
}

#[test]
fn wrapped_old_cancellation_opens_and_several_are_a_batch() {
    let fonts = Fonts::new().unwrap();
    let invoice = std::fs::read_to_string("tests/samples/evento-nfe-cancelamento-antigo.xml").unwrap();
    let cancellation = &invoice[invoice.find("<procCancNFe").unwrap()..];
    let expected = parse(&invoice, &fonts).unwrap().title;
    assert_eq!(parse(&format!("<x>{cancellation}</x>"), &fonts).unwrap().title, expected);
    let several = parse(&format!("<x>{cancellation}{cancellation}</x>"), &fonts);
    assert_eq!(several.err(), Some(fiscaldoc::documents::OpenError::Batch));
}

#[test]
fn author_and_protocols_are_not_confused_with_those_of_the_invoice() {
    let xml = std::fs::read_to_string("tests/samples/evento-nfe-cancelamento.xml").unwrap();
    let (event, reply) = xml.split_once("<retEvento").unwrap();
    let event = event
        .replace("<CNPJ>11222333000181<", "<CNPJ>12222333000144<")
        .replace("999999999999990", "141260000000017")
        .replace("<cOrgao>41<", "<cOrgao>91<")
        .replace("<nSeqEvento>1<", "<nSeqEvento>3<")
        .replace("<xJust>TEXTO DE AMOSTRA<", "<xJust>PEDIDO DESFEITO<");
    let reply = reply
        .replace("<nProt>999999999999990", "<nProt>141260000000029")
        .replace("<nSeqEvento>1<", "<nSeqEvento>3<")
        .replace("<xMotivo>TEXTO DE AMOSTRA<", "<xMotivo>Evento registrado<");
    let page = shown(&parse(&format!("{event}<retEvento{reply}"), &Fonts::new().unwrap()).unwrap());
    for expected in [
        "CHAVE DE ACESSO\n4126 0911 2223 3300 0181 5500 2000 0391 6811 5203 4112\n\
            PROTOCOLO DE AUTORIZAÇÃO\n141260000000017\nDOCUMENTO\nNF-e\nNÚMERO\n000.039.168\nSÉRIE\n2\n\
            CNPJ / CPF DO EMITENTE\n11.222.333/0001-81\n",
        "CÓDIGO\n110111\nSEQUÊNCIA\n3\nDATA E HORA\n18/09/2026 16:10:00\n\
            CNPJ / CPF DO AUTOR\n12.222.333/0001-44\nÓRGÃO\n91\nAMBIENTE\nProdução\nVERSÃO\n1.00\n",
        "JUSTIFICATIVA\nPEDIDO DESFEITO\n",
        "PROTOCOLO DO EVENTO\n141260000000029\nDATA E HORA DA RESPOSTA\n18/09/2026 16:10:22\nSTATUS\n135\n\
            MOTIVO\nEvento registrado",
    ] {
        assert!(page.contains(expected), "ausente: {expected}\n{page}");
    }
}
