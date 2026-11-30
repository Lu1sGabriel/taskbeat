# PR-45: avaliação do campo de texto com foco

**L** = li no código ou na documentação. **D** = deduzo. Nada foi compilado nem testado. O `src/` é o da cópia `m3`.

## Conclusão
- **A premissa central do plano está errada.** O card do Windows **não** é `WS_EX_NOACTIVATE` e já recebe foco e teclado. O risco da tabela (plano:872) e a troca de estilo (plano:562) saem.
- O trabalho real é o editor, o IME e o teclado no Linux.
- "M" vale só para Windows + Mac nativo. Para os três, com IME, é **G+** (2000–3000 linhas).
- Recomendo: núcleo comum + Windows agora, Mac com `NSTextField`, Linux junto do PR-71.

## 1. Código (L)

**Windows, card**
- `Class::Flyout` usa `WINDOW_EX_STYLE(0)`; só Widget, UpNext e LockKeys têm `NOACTIVATE` (`overlay/window.rs:139-145`).
- O `flyout_proc` não trata `WM_MOUSEACTIVATE`; trata `WM_ACTIVATE` e `WM_KEYDOWN` só para Esc (`window.rs:94-97`).
- O card abre com `ShowWindow(SW_SHOW)` + `SetForegroundWindow` (`overlay/acrylic.rs:314-316`), chamado por `show(true)` (`flyout.rs:380`). O retorno é ignorado.
- O laço já tem `TranslateMessage` (`frame_loop.rs:165`).
- O card fecha ao perder o foco (`input.rs:242-246`). Já há duas exceções: menu modal (`flyout.rs:104-112`) e player que rouba o foco (`input.rs:241`).
- O fechamento por inatividade olha só o mouse (`frame_loop.rs:505`; padrão 6 s, `config.rs:748`). **Digitar com o mouse fora fecharia o card.**
- O precedente de trocar `GWL_EXSTYLE` é a letra em tela cheia (`lyrics_overlay/window.rs:476-493`), sem `SetWindowPos` depois, e com `SetForegroundWindow` + `SetFocus` (`:601-602`).

**Windows, campos das configurações**
- Busca: `String` + bool (`settings/mod.rs:437-438`). `search_char` só acrescenta no fim, apaga o último `char`, trata Enter/Esc, com limite de 40 (`search.rs:52-67`).
- Hex: 6 dígitos (`window.rs:607-632`), caixa própria (`pages.rs:619-635`, `:741`).
- Desenho: `controls.rs:295-353`, com cursor fixo no fim, sem piscar, medido por `mask().used_width()`.
- **Não existem:** posição de cursor, seleção, setas/Home/End/Delete, clique, rolagem horizontal, área de transferência, IME. Busquei `WM_IME`, clipboard e caret e não achei.
- Um bug: `char::from_u32(ch)` por `WM_CHAR` descarta cada metade de um par substituto, então emoji nunca entra (`search.rs:61`).
- Segundo: a busca deixa passar repetição e Ctrl+letra vira controle (descartado), logo Ctrl+V não faz nada.
- **Extraível de verdade:** a moldura e o `fold()` (D: ~60 linhas). O resto é novo; "extrair" é um nome otimista.

**Texto:** não há teste de posição. `mask`/`mask_wrapped` devolvem só máscara (`text.rs:400,413`); `used_width` está em `render.rs:379`.
- D: medir prefixos gera N entradas de cache e erra com kerning ou escrita complexa. Faltam `caret_x(texto, byte)` e `hit(x)` nos três motores: DirectWrite `HitTestTextPosition`, CoreText `CTLineGetOffsetForStringIndex`, clusters do HarfBuzz.

**Mac**
- `NSPanel` Borderless|NonactivatingPanel, `becomesKeyOnlyIfNeeded(true)` (`mac/notch.rs:202-218`). Não há subclasse do painel nem `canBecomeKey`. A vista não tem `keyDown` nem `acceptsFirstResponder` (`:998-1058`).
- App `Accessory` (`mac/mod.rs:133`). Não há `setMainMenu` em `src/mac`.
- Fecha 320 ms após o mouse sair (`notch.rs:589`).
- O monitor global é **só de mouse** (`:244`).

**Linux**
- Wayland: `KeyboardInteractivity::None` (`wayland.rs:161`); layer-shell vinculado em 1..=4 (`:221`); o seat só pega ponteiro (`:676-695`) e o `serial` do `Enter` não é guardado (`:702`).
- X11: `override_redirect(1)`, sem máscara de tecla (`x11.rs:70-77`), tipo DOCK.
- `WinEv` não tem tecla (`window.rs:20-40`). O `poll` vigia 2 descritores (`island.rs:930`). Fecha em 320 ms (`:408`).
- Não há tela de configurações: abre o `config.toml` (`tray.rs:109-117`). E o Linux está **"em teste, sem versão publicada"** (`README.md:141-143`).

## 2. Documentação

**Windows**
- L: `NOACTIVATE` só impede a ativação por clique; ativa-se com `SetForegroundWindow`/`SetActiveWindow` ([estilos](https://learn.microsoft.com/en-us/windows/win32/winmsg/extended-window-styles)). Nem precisaria tirar o estilo.
- L: `SetWindowLongPtr` só vale por completo após `SetWindowPos` em dados em cache ([doc](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setwindowlongptrw)). D: se alguém ainda trocar, use `SWP_FRAMECHANGED`.
- L: `SetForegroundWindow` exige último evento de entrada, processo em primeiro plano etc., e **pode ser negado mesmo assim** ([doc](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-setforegroundwindow)). Quem recebe `WM_HOTKEY` ganha o direito ([Old New Thing](https://devblogs.microsoft.com/oldnewthing/20090226-00/?p=19013), lido via busca), o que cobre o `Win+Alt+F`. Combinações com Win são "reservadas ao sistema" ([doc](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-registerhotkey)).
- `WM_MOUSEACTIVATE` ([doc](https://learn.microsoft.com/en-us/windows/win32/inputdev/wm-mouseactivate)): nada a mudar no card.
- L: `WM_CHAR` traz unidades UTF-16 e pares substitutos ([doc](https://learn.microsoft.com/en-us/windows/win32/inputdev/wm-char)).
- L: sem tratamento, o IME desenha a própria composição e manda `WM_CHAR` ([doc](https://learn.microsoft.com/en-us/windows/win32/dxtecharts/using-an-input-method-editor-in-a-game), da era XP). Desenhando em linha: limpar `ISC_SHOWUICOMPOSITIONWINDOW` antes do `DefWindowProc` ([doc](https://learn.microsoft.com/en-us/windows/win32/intl/wm-ime-setcontext)), ler `GCS_COMPSTR/RESULTSTR/CURSORPOS/COMPATTR`, posicionar com [`ImmSetCandidateWindow`](https://learn.microsoft.com/en-us/windows/win32/api/imm/nf-imm-immsetcandidatewindow).
  - D: tratando `RESULTSTR`, não repassar, ou `WM_IME_CHAR` ([doc](https://learn.microsoft.com/en-us/windows/win32/intl/wm-ime-char)) duplica o texto. Em UTF-16, o cursor precisa de conversão para bytes (regra do CLAUDE.md:46).
  - D: IMM32 basta; [TSF](https://learn.microsoft.com/en-us/windows/win32/tsf/text-services-framework) (COM, `ITextStoreACP`) custaria 800+ linhas, sem ganho aqui.
- L, clipboard: `OpenClipboard` falha se outro o tem aberto; com `NULL`, `EmptyClipboard` zera o dono e `SetClipboardData` falha ([doc](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-openclipboard)). Memória `GMEM_MOVEABLE` passa ao sistema ([doc](https://learn.microsoft.com/en-us/windows/win32/dataxchg/clipboard-operations)). D: poucas tentativas curtas (3 × 10 ms), porque é a thread que desenha; sem renderização atrasada; limite de tamanho; ler até o NUL **e** até `GlobalSize`.
- Devolver o foco: guardar `GetForegroundWindow` antes de abrir e chamar `SetForegroundWindow` só se o card ainda for o primeiro plano (padrão em `webplayer.rs:664-674`). D: hoje, escondido o card, o Windows escolhe; já funciona assim.
- `EDIT` nativo: L, `UpdateLayeredWindow` fornece o conteúdo inteiro, sem o redirecionamento que `SetLayeredWindowAttributes` usa ([doc](https://learn.microsoft.com/en-us/windows/win32/winmsg/window-features)). D: um filho `EDIT` não aparece dentro do card; teria de ser janela sobreposta, opaca e sem acompanhar a animação.

**Mac** (L, pelo JSON da Apple)
- `canBecomeKey` é falso sem `titled`; sobrescrever em subclasse ([doc](https://developer.apple.com/documentation/appkit/nswindow/canbecomekey)).
- Painel não ativador com `becomesKeyOnlyIfNeeded` só vira key se a vista clicada devolve `needsPanelToBecomeKey` ([doc](https://developer.apple.com/documentation/appkit/nspanel/becomeskeyonlyifneeded)). Campos de texto querem o foco no clique ([doc](https://developer.apple.com/documentation/appkit/nsview/needspaneltobecomekey)). A configuração atual é a certa; **falta a subclasse**. `NonactivatingPanel` não ativa o app ([doc](https://developer.apple.com/documentation/appkit/nswindow/stylemask-swift.struct/nonactivatingpanel)), logo (D) `orderOut`/`resignKey` devolve o teclado sem trabalho.
- Vista própria exige [`NSTextInputClient`](https://developer.apple.com/documentation/appkit/nstextinputclient): marcado, seleção, `firstRect`, `doCommand`.
- ⌘C/V/A não tratados vão para os menus ([doc](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/EventOverview/HandlingKeyEvents/HandlingKeyEvents.html)). D: sem `mainMenu`, **⌘V não funciona nem no `NSTextField`**; criar menu Editar invisível ou `performKeyEquivalent`.
- Fora do PR-45, mas quebra o PR-70 (plano:723): monitor global de **teclas** exige Acessibilidade ([doc](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/EventOverview/MonitoringEvents/MonitoringEvents.html)). D: alternativa, Carbon `RegisterEventHotKey`.

**Wayland**
- L: `on_demand` desde a v4, foco definido pelo compositor, com commit (XML do `wayland-protocols-wlr-0.3.12`:246-281). GNOME/Mutter não tem layer-shell; phoc e Qtile estão na v3 ([tabela](https://wayland.app/protocols/wlr-layer-shell-unstable-v1)); pedir `on_demand` a eles seria erro de protocolo (`invalid_keyboard_interactivity`, XML:369) ⇒ conferir versão.
  - D: `on_demand` não *pede* o foco; depende do clique. Atalho global não existe por esse caminho.
- L: o `wl_keyboard` entrega só um keymap XKB, códigos +8 e a repetição para o cliente fazer (`wayland-client-0.31.15/wayland.xml`:2594-2751). Precisa de libxkbcommon ([guia](https://xkbcommon.org/doc/current/md_doc_2quick-guide.html)). **Acentos mortos (á, ã, do ABNT2) vêm do [Compose](https://xkbcommon.org/doc/current/group__compose.html)**: sem ele, português já quebra, antes de qualquer japonês.
- L: IME é `zwp_text_input_v3`: Mutter, KWin, Sway, Hyprland, niri, COSMIC sim; Wayfire, Weston, Cage não ([tabela](https://wayland.app/protocols/text-input-unstable-v3)).
- L: a seleção só chega a quem tem foco ([wl_data_device](https://wayland.app/protocols/wayland)). Copiar exige `serial`.

**X11 (e GNOME via XWayland)**
- L: ICCCM: ninguém transfere foco a janela override-redirect; para teclas, capturar o teclado ou ter **outra janela normal** que receba `WM_TAKE_FOCUS`; `SetInputFocus` com timestamp do evento, nunca `CurrentTime` ([ICCCM](https://xorg.freedesktop.org/archive/X11R7.7/doc/xorg-docs/icccm/icccm.html)). O `SetInputFocus` puro do plano:566 vai contra isso.
- D: no XWayland do GNOME a captura não afeta janelas Wayland; é o caso mais incerto de todos.
- IME por XIM; x11rb não tem. `xim` 0.5.0: MIT, x11rb 0.13 ([manifesto](https://docs.rs/crate/xim/0.5.0/source/Cargo.toml.orig)); a 0.6.0 pede x11rb 0.14 ([manifesto](https://docs.rs/crate/xim/latest/source/Cargo.toml.orig)). Colar: CLIPBOARD, INCR.

## 3. Dependências
| Sistema | Novo | Pacote |
|---|---|---|
| Windows | features `Win32_UI_Input_Ime` e `Win32_System_DataExchange`, já na crate `windows` 0.62.2 (`Cargo.toml`:690,580) | nada |
| Mac | nada (`NSTextField`/`NSPasteboard` já em `objc2-app-kit`) | nada |
| Linux | libxkbcommon (MIT): FFI própria como `ft.rs:137`, ou [`xkbcommon-dl`](https://docs.rs/crate/xkbcommon-dl/latest) 0.4.2 (MIT); X11: + libxkbcommon-x11 ou tabela XKB; opcional `xim` (+ `xim-parser`, `xim-ctext`, `ahash`, `hashbrown`) | `libxkbcommon0` no `Depends` do `build-linux.sh`, `-dev` no CI, aviso em `tools/third_party_notices.py:95-97` |

Todas as licenças que achei passam no `deny.toml`; não conferi as das transitivas do `xim`.
D: carregar com `dlopen` evita que o app deixe de abrir sem a biblioteca. `text-input-v3` e `on_demand` já vêm nas crates atuais.

## Estimativa (D; linhas novas)
| Parte | Linhas | Esforço |
|---|---|---|
| Núcleo `TextField` puro (edição, grafemas, pré-edição, rolagem) + desenho | 450–600, com testes | M |
| Medição/hit nos 3 motores | 150–250 | P |
| Windows: teclas, clipboard, IMM, foco | 350–500 | M |
| Mac com `NSTextField` / com `NSTextInputClient` | 200–300 / 400–600 | M / G |
| Wayland: teclado, Compose, repetição, text-input, clipboard | 600–900 | G |
| X11: foco, teclas, XIM, seleções | 500–800 | G |

**Campo próprio nos três: 2400–3600 (G+).** Núcleo + Windows: 900–1300 (M alto). Grafemas: basta agrupar combinantes, ZWJ e seletores; `unicode-segmentation` seria dependência nova.

## Alternativas
- **(a) Próprio nos três:** consistente, porém metade do custo é o Linux, não publicado.
- **(b) Nativo:** Windows ruim (layered). Mac **melhor** que próprio: IME, ditado e acessibilidade de graça; custo: alinhar uma vista sobre o `CALayer` durante a animação (mostrar só com a página parada). Linux não tem nativo sem GTK/Qt.
- **(c) Windows primeiro:** aproveita o foco que já existe e dá um cliente real imediato (busca e hex das configurações).
- **(d) Janelinha normal:** resolve só **foco**, não edição/IME/Compose. No Windows é desnecessária. No Linux ajuda no foco (xdg_toplevel; X11 gerenciada) mas mantém xkb + IME; a forma barata é `kdialog`/`zenity --entry` como processo (~80 linhas, IME do toolkit, nem sempre instalado).
- **(e) Adiar tudo ao M6:** honesto, pois ninguém usa o campo no M3 (páginas vazias, plano:551). Perde-se o teste cedo. O "+" das playlists (plano:745) precisa só de **ler o clipboard**, não do campo.

## Decisões do dono
1. **Escopo no M3?** Recomendo dividir: PR-45a (núcleo + Windows, usado nas duas caixas das configurações e num campo de debug no card); PR-45b (Mac nativo); PR-45c (Linux) no M6, com o PR-71.
2. **IME no Windows: composição em linha ou janela padrão do sistema?** Recomendo em linha só na pré-edição; a janela de candidatos continua do sistema.
3. **Linux: campo próprio ou diálogo do sistema?** Recomendo diálogo (`kdialog`/`zenity`) na 2.0, escondendo a lupa se faltar; campo próprio quando o Linux for publicado.
4. **Corrigir o plano?** Sim: plano:562, :872 e proximas-versoes:293-295 partem de fato errado; F4 muda, e o PR-70 do Mac precisa de outro atalho.

## Riscos
- Fechar o card enquanto se digita: por inatividade, 320 ms de mouse fora, ou `Deactivate` vindo da janela de candidatos (D: normalmente não ativa; conferir). Campo focado e composição precisam segurar o card.
- `SetForegroundWindow` negado: o card abre sem teclado. Só mostrar cursor quando o `WM_SETFOCUS` chegar.
- Esc na composição cancela o IME, não fecha o card: `Ev::Escape` vem de `WM_KEYDOWN` (`window.rs:97`) — D: com IME chega `VK_PROCESSKEY`, conferir.
- Panic (`abort`): índices do IME são dado externo; nada de fatiar sem `is_char_boundary`.
- Reentrância: IME/clipboard dentro do `wndproc` ⇒ só empilhar em `EVENTS`, e copiar `GCS_*` na hora (o `HIMC` só vale ali).
- `TextRenderer` põe cada tecla no cache; privacidade: texto digitado nunca no log.
- CPU parado: cursor piscando acorda o laço; usar timer de 530 ms só com foco.

## Testes
**Automáticos:** núcleo (inserir/apagar/selecionar com emoji ZWJ, combinantes, `İ`, limite, colar com `\n`/NUL); par substituto em duas mensagens; máquina de pré-edição com sequências gravadas; índices fora da faixa sem panic; `caret_x` crescente e ida e volta `hit(caret_x(i)) == i`; captura do campo; `#[ignore]` para clipboard. No Linux o CI já tem Xvfb + `xdotool` e Sway + `wlrctl` (`linux/ci-shots.sh:159,229`): `xdotool type` cobre X11; D: `wtype` seria novo. Compose testável com keymap fixo.

**Só à mão:** IME japonês (MS-IME, Google; kotoeri; fcitx5/ibus) — conversão por frase, posição dos candidatos em 125–175% e segundo monitor, Esc, reconversão, troca de IME no meio; coreano; Win+. (emoji); Win+V; dead keys ABNT2; foco devolvido a navegador, jogo e janela elevada; Narrador/VoiceOver (D: campo próprio é **invisível** sem UIA; `NSTextField` não).

## Não confirmado
- Suporte a `on_demand` na prática por compositor.
- Comportamento de foco no XWayland do GNOME.
- Interação do `NSTextField` no painel de nível 27 com a janela de candidatos (D: pode ficar por baixo).

Estes três e o item do Esc pedem um protótipo curto antes de fechar o escopo.
