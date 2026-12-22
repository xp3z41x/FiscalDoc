use fiscaldoc::canvas::Item;
use fiscaldoc::documents::{OpenError, open, parse};
use fiscaldoc::text::Fonts;
use std::path::Path;

fn error_of(name: &str) -> OpenError {
    open(&Path::new("tests/samples").join(name), &Fonts::new().unwrap()).err().expect("deveria ser recusado")
}

#[test]
fn unsupported_model_is_named() {
    let error = error_of("recusar-cteos.xml");
    assert_eq!(error, OpenError::UnsupportedModel("67".to_owned()));
    assert!(error.to_string().contains("“67”"));
}

#[test]
fn cash_transport_guide_is_refused_as_model_64() {
    let fonts = Fonts::new().unwrap();
    for xml in ["<GTVe/>", "<GTVeProc><GTVe/></GTVeProc>"] {
        assert_eq!(parse(xml, &fonts).err(), Some(OpenError::UnsupportedModel("64".to_owned())));
    }
}

#[test]
fn batches_and_bare_responses_are_not_shown_in_part() {
    let fonts = Fonts::new().unwrap();
    for xml in ["<enviNFe><NFe/><NFe/></enviNFe>", "<envEvento><evento/><evento/></envEvento>"] {
        assert_eq!(parse(xml, &fonts).err(), Some(OpenError::Batch));
    }
    assert_eq!(parse("<retEnvEvento/>", &fonts).err(), Some(OpenError::ResponseOnly));
}

fn notice_shown(protocol: &str, emission: &str) -> bool {
    let xml = format!(
        "<nfeProc><NFe><infNFe><ide><mod>55</mod><tpEmis>{emission}</tpEmis><tpAmb>1</tpAmb></ide></infNFe></NFe>\
        {protocol}</nfeProc>"
    );
    let document = parse(&xml, &Fonts::new().unwrap()).unwrap();
    document.pages[0]
        .iter()
        .any(|item| matches!(item, Item::Text { content, .. } if content.contains("SEM PROTOCOLO DE AUTORIZAÇÃO")))
}

#[test]
fn every_authorizing_status_is_accepted() {
    let protocol = |status: &str| {
        format!("<protNFe><infProt><nProt>141260000000001</nProt><cStat>{status}</cStat></infProt></protNFe>")
    };
    for status in ["100", "120", "150"] {
        assert!(!notice_shown(&protocol(status), "1"), "{status}");
    }
    assert!(notice_shown(&protocol("204"), "1"));
    assert!(notice_shown("", "1"));
    assert!(!notice_shown("", "5"));
}

#[test]
fn unrelated_xml_is_refused_by_its_root() {
    assert_eq!(error_of("recusar-nao-fiscal.xml"), OpenError::NotFiscal("Project".to_owned()));
}

#[test]
fn broken_and_empty_files_are_invalid_xml() {
    assert!(matches!(error_of("recusar-truncado.xml"), OpenError::InvalidXml));
    assert!(matches!(error_of("recusar-vazio.xml"), OpenError::InvalidXml));
}

#[test]
fn missing_file_is_unreadable() {
    assert_eq!(error_of("nao-existe.xml"), OpenError::Unreadable);
}

#[test]
fn unknown_event_still_opens() {
    let xml = r#"<evento xmlns="http://www.portalfiscal.inf.br/nfe"><infEvento><tpAmb>1</tpAmb>
        <tpEvento>999999</tpEvento><detEvento><descEvento>Evento Inédito</descEvento>
        <campoNovo>conteúdo novo</campoNovo></detEvento></infEvento></evento>"#;
    let fonts = Fonts::new().unwrap();
    let document = parse(xml, &fonts).unwrap();
    assert_eq!(document.title, "Evento Inédito - NF-e");
    for expected in ["campoNovo", "conteúdo novo"] {
        assert!(document.pages[0].iter().any(|item| matches!(item, Item::Text { content, .. } if content == expected)));
    }
    let undescribed = parse(&xml.replace("<descEvento>Evento Inédito</descEvento>", ""), &fonts).unwrap();
    assert_eq!(undescribed.title, "Evento 999999 - NF-e");
}

fn page_text(xml: &str) -> String {
    let document = parse(xml, &Fonts::new().unwrap()).unwrap();
    let texts = document.pages.iter().flatten().filter_map(|item| match item {
        Item::Text { content, .. } => Some(content.as_str()),
        _ => None,
    });
    texts.collect::<Vec<_>>().join("\n")
}

fn sample(name: &str) -> String {
    std::fs::read_to_string(Path::new("tests/samples").join(name)).unwrap()
}

#[test]
fn cancelled_documents_are_announced() {
    let invoice = sample("nfe-homologacao.xml");
    for status in ["101", "135", "151", "155"] {
        let test = invoice.replace("<cStat>100</cStat>", &format!("<cStat>{status}</cStat>"));
        assert!(page_text(&test).contains("DOCUMENTO CANCELADO"), "{status}");
        assert!(page_text(&test).contains("AMBIENTE DE HOMOLOGAÇÃO"), "{status}");
        let real = page_text(&test.replace("<tpAmb>2</tpAmb>", "<tpAmb>1</tpAmb>"));
        assert!(real.contains("DOCUMENTO CANCELADO – SEM VALOR FISCAL"), "{status}");
        assert!(!real.contains("SEM PROTOCOLO"), "{status}");
    }
}

#[test]
fn protocol_of_another_document_does_not_authorize() {
    let invoice = |id: &str, stated: &str| {
        format!(
            "<nfeProc><NFe><infNFe Id=\"{id}\"><ide><mod>55</mod><tpEmis>5</tpEmis><tpAmb>1</tpAmb></ide></infNFe></NFe>\
            <protNFe><infProt><chNFe>{stated}</chNFe><nProt>1</nProt><cStat>100</cStat></infProt></protNFe></nfeProc>"
        )
    };
    let (own, other) = ("1".repeat(44), "2".repeat(44));
    let notice = "PROTOCOLO DE OUTRO DOCUMENTO – SEM VALOR FISCAL";
    assert!(page_text(&invoice(&format!("NFe{own}"), &other)).contains(notice));
    assert!(!page_text(&invoice(&format!("NFe{own}"), &own)).contains(notice));
    assert!(!page_text(&invoice("", &other)).contains(notice));
}

#[test]
fn documents_inside_other_wrappers_are_found() {
    let fonts = Fonts::new().unwrap();
    let whole = sample("nfe-homologacao.xml");
    let invoice = whole.split_once("?>").map_or(whole.as_str(), |(_, body)| body);
    let direct = parse(&whole, &fonts).unwrap();
    for wrapped in [format!("<lote>{invoice}</lote>"), format!("<Envelope><Body><x>{invoice}</x></Body></Envelope>")] {
        assert_eq!(page_text(&wrapped), page_text(&whole));
        assert_eq!(parse(&wrapped, &fonts).unwrap().title, direct.title);
    }
    assert_eq!(parse(&format!("<lote>{invoice}{invoice}</lote>"), &fonts).err(), Some(OpenError::Batch));
    let answer = "<Envelope><retEnviNFe xmlns=\"http://www.portalfiscal.inf.br/nfe\"/></Envelope>";
    assert_eq!(parse(answer, &fonts).err(), Some(OpenError::ResponseOnly));
    assert_eq!(parse("<a><return/></a>", &fonts).err(), Some(OpenError::NotFiscal("a".to_owned())));
}

#[test]
fn harmless_defects_before_the_root_are_tolerated() {
    let fonts = Fonts::new().unwrap();
    let whole = sample("nfe-homologacao.xml");
    let body = whole.split_once("?>").map_or(whole.as_str(), |(_, body)| body);
    for start in ["\r\n<?xml version=\"1.0\"?>", "<?xml version=\"1.0\" encoding=“UTF-8”?>", "<!DOCTYPE nfeProc>"] {
        assert!(parse(&format!("{start}{body}"), &fonts).is_ok(), "{start}");
    }
    assert_eq!(parse("<!DOCTYPE html><html/>", &fonts).err(), Some(OpenError::NotFiscal("html".to_owned())));
}

#[test]
fn missing_model_is_explained() {
    let error = parse("<NFe><infNFe/></NFe>", &Fonts::new().unwrap()).err().unwrap();
    assert!(error.to_string().contains("não informa o modelo"));
}

#[test]
fn file_locked_by_another_program_is_named_as_such() {
    use std::os::windows::fs::OpenOptionsExt;
    let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join("em-uso.xml");
    std::fs::write(&path, "<a/>").unwrap();
    let _held = std::fs::OpenOptions::new().read(true).share_mode(0).open(&path).unwrap();
    assert_eq!(open(&path, &Fonts::new().unwrap()).err(), Some(OpenError::InUse));
}

#[test]
fn entity_declarations_are_refused_before_they_expand() {
    let bomb = format!("<!DOCTYPE n [<!ENTITY a \"{}\">]><n>{}</n>", "x".repeat(1000), "&a;".repeat(1000));
    assert_eq!(parse(&bomb, &Fonts::new().unwrap()).err(), Some(OpenError::InvalidXml));
}

#[test]
fn complete_files_of_other_kinds_are_not_called_responses() {
    let fonts = Fonts::new().unwrap();
    let namespace = "xmlns=\"http://www.portalfiscal.inf.br/x\"";
    for (root, body) in [("ProcInutNFe", "<inutNFe/><retInutNFe/>"), ("nfcomProc", "<NFCom/><protNFCom/>")] {
        let error = parse(&format!("<{root} {namespace}>{body}</{root}>"), &fonts).err();
        assert_eq!(error, Some(OpenError::NotFiscal(root.to_owned())));
    }
    let other = format!("<Envelope><cteOSProc {namespace}><CTeOS/><protCTe/></cteOSProc></Envelope>");
    assert_eq!(parse(&other, &fonts).err(), Some(OpenError::UnsupportedModel("67".to_owned())));
    let social = "<eSocial><eventos><evento Id=\"1\"><eSocial/></evento><evento Id=\"2\"/></eventos></eSocial>";
    assert_eq!(parse(social, &fonts).err(), Some(OpenError::NotFiscal("eSocial".to_owned())));
    let answer = "<Envelope><nfeResultMsg xmlns=\"http://www.portalfiscal.inf.br/nfe/wsdl/NFeAutorizacao4\">\
        <retEnviNFe xmlns=\"http://www.portalfiscal.inf.br/nfe\"/></nfeResultMsg></Envelope>";
    assert_eq!(parse(answer, &fonts).err(), Some(OpenError::ResponseOnly));
}

#[test]
fn waybill_and_manifest_batches_are_refused() {
    let fonts = Fonts::new().unwrap();
    for (name, root, bare) in [
        ("cte-400-rodoviario.xml", "enviCTe", "CTe"),
        ("cte-simplificado.xml", "enviCTeSimp", "CTeSimp"),
        ("mdfe-300-rodoviario.xml", "enviMDFe", "MDFe"),
    ] {
        let direct = format!("<{root}><{bare}/><{bare}/></{root}>");
        assert_eq!(parse(&direct, &fonts).err(), Some(OpenError::Batch), "{root}");
        let whole = sample(name);
        let document = whole.split_once("?>").unwrap().1;
        assert!(parse(&format!("<lote>{document}</lote>"), &fonts).is_ok(), "{name}");
        let several = format!("<lote>{document}{document}</lote>");
        assert_eq!(parse(&several, &fonts).err(), Some(OpenError::Batch), "{name}");
    }
}

#[test]
fn denied_documents_are_announced_whatever_the_denial_code() {
    for name in ["nfe-issqn.xml", "nfce-varios-pagamentos.xml", "cte-400-rodoviario.xml", "mdfe-300-rodoviario.xml"] {
        let authorized = sample(name);
        assert!(!page_text(&authorized).contains("USO DENEGADO"), "{name}");
        for status in ["110", "301", "302", "303"] {
            let denied = authorized.replace("<cStat>100</cStat>", &format!("<cStat>{status}</cStat>"));
            assert_ne!(denied, authorized, "{name}");
            let page = page_text(&denied);
            assert!(page.contains("USO DENEGADO – SEM VALOR FISCAL"), "{name} {status}");
            assert!(!page.contains("SEM PROTOCOLO"), "{name} {status}");
        }
    }
}
