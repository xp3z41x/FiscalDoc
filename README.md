<div align="center">

<img src="assets/logo.svg" width="112" alt="Logotipo do FiscalDoc">

# FiscalDoc

**Abra o XML. Veja o documento. Imprima.**

Visualizador e impressor gratuito de NF-e, NFC-e, CT-e e MDF-e para Windows.

<br>

<img src="assets/telas/danfe.png" width="860" alt="Uma NF-e aberta no FiscalDoc">

</div>

<br>

## Por que usar

- **Simples.** Abra o arquivo e o documento aparece pronto para conferir ou imprimir.
- **Privado.** Não usa a internet: suas notas não saem do computador.
- **Sem cadastro.** Não pede conta, certificado digital nem configuração.
- **Fiel ao papel.** Segue os modelos oficiais, com códigos de barras e QR Codes no tamanho exigido.
- **Atento.** Avisa quando o documento está cancelado, denegado ou sem autorização.

## O que ele abre

| Arquivo XML | O que você vê |
|:--|:--|
| **NF-e** | DANFE em folha A4, ou o DANFE Simplificado em bobina |
| **NFC-e** | Cupom em bobina de 80 mm, com QR Code |
| **CT-e** | DACTE em folha A4 |
| **MDF-e** | DAMDFE em folha A4 |
| **Eventos** | Cancelamento, carta de correção, manifestação e outros, em folha A4 |

<div align="center">
<br>
<img src="assets/telas/nfce.png" width="425" alt="Uma NFC-e aberta no FiscalDoc">
<img src="assets/telas/dacte.png" width="425" alt="Um CT-e aberto no FiscalDoc">
</div>

## Como usar

1. Clique em **Abrir** e escolha o XML, ou arraste o arquivo para a janela.
2. Confira o documento na tela.
3. Clique em **Imprimir**.

No Explorador de Arquivos, você também pode clicar no XML com o botão direito e escolher **Abrir com** › **FiscalDoc**.

<div align="center">
<br>
<img src="assets/telas/inicio.png" width="640" alt="Tela inicial do FiscalDoc">
</div>

### Atalhos do teclado

| Atalho | Ação |
|:--|:--|
| <kbd>Ctrl</kbd> + <kbd>O</kbd> | Abrir um arquivo |
| <kbd>Ctrl</kbd> + <kbd>P</kbd> | Imprimir |
| <kbd>Ctrl</kbd> + <kbd>+</kbd> / <kbd>Ctrl</kbd> + <kbd>-</kbd> | Aumentar ou diminuir o zoom (ou <kbd>Ctrl</kbd> + roda do mouse) |
| <kbd>Ctrl</kbd> + <kbd>0</kbd> | Tamanho real |
| <kbd>Page Up</kbd> / <kbd>Page Down</kbd> | Página anterior ou próxima |

## Instalação

Funciona no Windows 10 (versão 1607 ou posterior) e no Windows 11, em computadores de 64 bits.

1. Baixe o **[FiscalDoc-Setup.exe](https://github.com/xp3z41x/FiscalDoc/releases/latest/download/FiscalDoc-Setup.exe)**.
2. Escolha se quer instalar só para você ou para todos os usuários do computador.
3. Deixe marcada a opção **Abrir arquivos .xml com o FiscalDoc**, se quiser abrir as notas com dois cliques.

> [!NOTE]
> O instalador não tem assinatura digital, por isso o Windows pode mostrar um aviso. Para continuar, clique em **Mais informações** e em **Executar assim mesmo**.
>
> Se os arquivos `.xml` já abrem em outro programa, o Windows pede que você confirme a troca nas Configurações.

## Perguntas frequentes

<details>
<summary><b>O FiscalDoc consulta a nota na SEFAZ?</b></summary>
<br>
Não. Ele mostra o que está no XML. Se a nota foi cancelada depois que o arquivo foi salvo, o arquivo pode não ter essa informação. Para confirmar a situação atual, consulte a chave de acesso no portal da SEFAZ.
</details>

<details>
<summary><b>A impressão saiu menor que o normal. Por quê?</b></summary>
<br>
O documento sai em tamanho real sempre que cabe na área que a impressora consegue imprimir. Com margens largas ou papel menor, ele é reduzido só o necessário. Confira o tamanho do papel na janela de impressão.
</details>

<details>
<summary><b>A janela aparece com falhas ou não abre direito.</b></summary>
<br>
Pode ser o driver da placa de vídeo. Crie uma cópia do atalho do FiscalDoc, abra as <b>Propriedades</b> dela e acrescente <code>--cpu</code> ao final do campo <b>Destino</b>. O resultado é o mesmo, sem usar a placa de vídeo.
</details>

<br>

---

<div align="center">
<sub>

Os documentos das imagens são fictícios. Distribuído sob a licença [MIT](LICENSE).<br>
Para compilar: Rust (MSVC) e `cargo build --release`. Detalhes técnicos em [CLAUDE.md](CLAUDE.md).

</sub>
</div>
