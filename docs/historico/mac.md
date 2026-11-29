# Histórico: Mac

## 1.4.3 (branch `hotfix/1.4.3`, etapa 1)

**PR-16 `fix(mac,atualizacao): aviso de versão não congela a ilha`** (B12)
- **O que congelava** (`src/mac/update.rs:15` e `:38`): o `runModal` rodava
  dentro de um `exec_async` na fila principal. O laço modal ignora mouse e
  teclado das outras janelas, e a fila serial deixava `media_changed`,
  `launchers_changed` e `config_changed` esperando.
- **Agora:** um `NSPanel` próprio, não modal (`Titled | Closable |
  UtilityWindow`, nível flutuante, `setHidesOnDeactivate(false)`). `show()`
  volta logo; os botões chamam seletores novos do `Target` (`updateOpen:`,
  `updateLater:`, `updateSkip:`). Enter abre a página; Esc, o x da janela e
  "Depois" contam como "Depois" (`windowWillClose:`). Painel e oferta ficam
  num `thread_local` até a escolha, com guarda contra uma segunda oferta, e o
  painel fechado fica guardado até o próximo (não é solto de dentro do
  próprio `close`). Nada de `NSAlert::window()` sem `runModal`.
- **Timers** da ilha (`notch.rs`), da letra (`lyrics.rs`) e do aviso de
  teclas (`osd.rs`): `compat::common_timer`, em `NSRunLoopCommonModes`.
  Seguem com o menu da barra aberto. Os três `with` usam `try_borrow_mut`,
  então um tick reentrante é pulado (conferido no código).
- Nenhuma feature nova no `Cargo.toml`.

**PR-11** (B3): `mac/media.rs` e `mac/osd.rs` trocam `Instant::now() - d` por
`clock::back` (no Unix não era crash; foi para padronizar).

**Não verificado:** o aviso num Mac de verdade (só o CI compila e roda os
testes); a reentrância dos ticks da letra e do aviso em tempo de execução.

**Pendente:** a tolerância e o invalidate dos timers (D4) ficam para o PR-24,
que mexe nas mesmas linhas.

## 2.0 (branch `m2a`, etapa 2a, M2)

**PR-24 `perf(mac): fim do osascript a cada 3 s e timers o dia todo`** (D1, D4, D19-D22)
- A reserva por AppleScript só consulta com o Spotify ou a Música abertos
  (`NSRunningApplication`, sem abrir processo). O plano pedia "ou o adaptador
  nunca publicou"; como o script só lê esses dois apps, consultar com os dois
  fechados só abriria processos. Abertos e sem resposta: 3 a 30 s.
- `osascript` com prazo de 3 s: `stdin` nulo, saídas em pipe, `kill` e sempre
  `wait`.
- A ilha tem 10% de tolerância no timer; o do OSD existe só com a opção ligada
  (recriado no `config_changed`); o da letra para com a janela escondida (a
  música nova a acorda, `lyrics::media_changed`).
- Volume: no máximo uma gravação a cada 30 ms, com a última garantida no
  soltar do botão ou no próximo tique. A saída padrão é avisada pelo
  `AudioObjectAddPropertyListenerBlock`.
- Capa comparada por hash e tamanho; `refresh()` das configurações pula com a
  janela escondida (e roda ao reabrir).

**PR-25 `perf(mac): quadro sem cópias e sem acumular memória`** (D2, D3, V8, V9)
- `to_cgimage` recebe o `Vec` e o entrega ao `CGDataProvider` com callback de
  liberação; sRGB guardado por thread; confere `px.len() >= w*h`.
- O fundo animado em tela cheia, sozinho, anda a 12 quadros/s (`BG_FPS`).
  Compor só o texto sobre o último fundo pediria outra camada: ficou a taxa.
- `autoreleasepool` nos laços de `launchers` e `media` e no
  `decode_with_nsimage`. Cache de texto com orçamento de 16 MB.

**PR-28 (Mac):** abrir app pelo `NSWorkspace`, sem o `open -b`.

**Correções da revisão:** prazo de 120 s para o `osascript` fora da thread de
mídia (o pedido de permissão ficava na tela e o comando se perdia); a reserva
volta a 3 s quando um player abre ou a pessoa mexe (parado: até 10 s; sem
resposta: até 30 s); o tique da letra não desenha com o ticker andando; letra
e OSD entregam o buffer sem clonar; a última gravação do volume vai em 30 ms;
a troca de saída só conta como vista depois de uma leitura que deu certo.

**Não verificado:** tudo em execução (só o CI compila e testa): processos por
hora, memória, timers, o diálogo de Automação e o Core Audio.

## 2.0 (branch `m2b`, etapa 2b, M2)

- **PR-29:** saíram o `catch_unwind`, `PANICS` e `MAX_PANICS` da ilha e da letra
  (inócuos com `panic = "abort"`); ficam o `try_borrow_mut` e o gancho de panic
  (`src/crash.rs`, agora comum).
- **Tipos fechados:** `Msg` para os seletores do `Target` (temporizador, vblank,
  menu, botões) e `Plain` para as propriedades do Core Audio. O ponteiro dos
  buffers do IOProc sai da raiz (`&raw const`).
- **PR-33:** `SAFETY` em todos os blocos, e os `define_class!` conferidos à mão
  contra os bindings do SDK (nenhuma assinatura diverge). Corrigido: a troca de
  idioma soltava a janela das configurações de dentro da ação do próprio
  controle (fica em `CLOSED` até a próxima); `autoreleasepool` na captura.
- Saiu o `settingsFrame:`, que ninguém chamava, e o `objc2-core-video`.

**Pendente:** ao pausar, as barras da ilha devem congelar como no Linux (mesma
conta do `continuous`; não verificado); `media::shutdown` pode mandar SIGTERM a um PID reciclado (janela
mínima); `licenses:` no `Target` sem uso.
**Não verificado:** tudo em execução (só o CI compila, testa e tira prints).

## 2.0 (branch `m2c`, etapa 2c, M2)

- A divisão do `ui` e o `DrawCtx` (ver `windows.md`): mudam as chamadas do aviso de
  Caps Lock (`OsdFrame`) e das prévias da ilha nas configurações (`PreviewSpec`).
