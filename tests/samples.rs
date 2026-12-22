use fiscaldoc::xml::{Element, decode};

fn cents(value: &str) -> i64 {
    let (integer, fraction) = value.split_once('.').unwrap_or((value, ""));
    format!("0{integer}{fraction:0<2}").parse().unwrap()
}

fn sum(group: Element, name: &str, value: &str) -> i64 {
    group.all(name).map(|item| cents(item.text(value))).sum()
}

fn check_invoice(name: &str, info: Element) {
    let total = info.at("total/ICMSTot");
    let services = cents(info.text("total/ISSQNtot/vServ"));
    let stated = |tag: &str| cents(total.text(tag));
    assert_eq!(sum(info, "det", "prod/vProd"), stated("vProd") + services, "{name} vProd");
    for tag in ["vFrete", "vSeg", "vDesc", "vOutro"] {
        assert_eq!(sum(info, "det", &format!("prod/{tag}")), stated(tag), "{name} {tag}");
    }
    assert_eq!(sum(info, "det", "imposto/vTotTrib"), stated("vTotTrib"), "{name} vTotTrib");
    let added: i64 = ["vProd", "vST", "vFCPST", "vFrete", "vSeg", "vOutro", "vII", "vIPI", "vIPIDevol"]
        .into_iter()
        .map(stated)
        .sum();
    let note = stated("vNF");
    assert_eq!(added + services - stated("vDesc") - stated("vICMSDeson"), note, "{name} vNF");
    let selective = cents(info.text("total/ISTot/vIS"));
    assert_eq!(sum(info, "det", "imposto/IS/vIS"), selective, "{name} vIS");
    let reform = info.at("total/IBSCBSTot");
    for (item, path) in [("gIBSUF/vIBSUF", "gIBS/gIBSUF/vIBSUF"), ("gCBS/vCBS", "gCBS/vCBS")] {
        let items = sum(info, "det", &format!("imposto/IBSCBS/gIBSCBS/{item}"));
        assert_eq!(items, cents(reform.text(path)), "{name} {path}");
    }
    if selective > 0 {
        let complete = note + selective + cents(reform.text("gIBS/vIBS")) + cents(reform.text("gCBS/vCBS"));
        assert_eq!(complete, cents(info.text("total/vNFTot")), "{name} vNFTot");
    }
    assert_eq!(sum(info.at("pag"), "detPag", "vPag") - cents(info.text("pag/vTroco")), note, "{name} vPag");
    if info.at("cobr").exists() {
        assert_eq!(sum(info.at("cobr"), "dup", "vDup"), cents(info.text("cobr/fat/vLiq")), "{name} vDup");
    }
}

#[test]
fn totals_of_the_samples_add_up() {
    let mut checked = 0;
    for entry in std::fs::read_dir("tests/samples").unwrap() {
        let path = entry.unwrap().path();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        if !["nfe-", "nfce-", "cte-", "mdfe-"].iter().any(|prefix| name.starts_with(prefix)) {
            continue;
        }
        let xml = decode(&std::fs::read(&path).unwrap());
        let tree = roxmltree::Document::parse(&xml).unwrap();
        let named = |tag: &str| tree.descendants().find(|node| node.tag_name().name() == tag).map(Element::new);
        if let Some(info) = named("infNFe").filter(|info| info.at("ide").exists()) {
            check_invoice(&name, info);
        } else if let Some(manifest) = named("infMDFe") {
            for (tag, count) in [("infCTe", "qCTe"), ("infNFe", "qNFe"), ("infMDFeTransp", "qMDFe")] {
                let linked: usize = manifest.at("infDoc").all("infMunDescarga").map(|city| city.all(tag).count()).sum();
                assert_eq!(linked, manifest.text(&format!("tot/{count}")).parse().unwrap_or(0), "{name} {count}");
            }
        } else if let Some(values) = named("vPrest").filter(|values| values.at("vTPrest").exists()) {
            assert_eq!(sum(values, "Comp", "vComp"), cents(values.text("vTPrest")), "{name}");
        } else {
            let info = named("infCte").unwrap();
            assert_eq!(sum(info, "det", "vPrest"), cents(info.text("total/vTPrest")), "{name}");
            assert_eq!(sum(info, "det", "vRec"), cents(info.text("total/vTRec")), "{name}");
        }
        checked += 1;
    }
    assert!(checked > 40, "{checked}");
}
