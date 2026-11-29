# Etapa 2a: vazamentos, consumo e APIs (M2, PR-20 a PR-28)

**Estado:** aceito em 28/11/2026 e implementado no branch `m2a` (ver
`docs/medicoes/2.0-m2a.md` e `docs/historico/`).

**Base:** `origin/release/2.0` = `441769f`. O trabalho vai para o branch novo
`m2a`, e a `release/2.0` só avança (fast-forward) depois do seu aceite do
resultado.

**Fontes:**
- `docs/plano-implementacao-2.0.md` (M2) e `docs/plano-proximas-versoes.md`
  (tabelas V, D e A), os dois no branch `release/2.0`;
- a consulta à documentação de 28/11/2026 ("Doc consultada", no fim). Ela mudou
  o plano em vários pontos, marcados com **[doc]**. Muitas referências de linha
  do plano eram da `main` antiga; as daqui são do `release/2.0`.

## Decisões desta etapa (rodada de perguntas)

| Pergunta | Resposta |
|---|---|
| Divisão do M2 | Em três: **2a** (PR-20 a PR-28, esta), 2b (PR-29 a PR-33), 2c (PR-34 a PR-39) |
| Sessões | Uma, em sequência |
| Medição no Windows | **Pode fechar o Taskbeat do dono** (o 1.4.1 instalado) durante as medições e **reabrir no fim** |
| Toolchain | **1.100.1**, no primeiro commit da etapa |

## Ordem

0. `ci: toolchain 1.100.1` no `rust-toolchain.toml`. **[doc]** O 1.100.1 saiu
   em 27/11/2026.
1. **Medição de base:**
   - fechar o Taskbeat do dono, depois de anotar o caminho e como foi aberto;
   - medir a **1.4.2** (tag `v1.4.2`) e a **`release/2.0`** de hoje no
     Windows, com `tools/measure.ps1`, nos cenários do PR-00;
   - gravar em `docs/medicoes/2.0-m2a.md`, na seção "antes".
2. PR-20, **depois** PR-22 (os dois mexem nas mesmas threads: `launchers.rs:216`
   e `mixer.rs:343`), depois PR-21, PR-23, PR-24, PR-25, PR-26, PR-27 e PR-28.
3. Medição "depois" de cada PR de consumo, mais uma no fim com tudo junto.
4. Suíte inteira, `graphify update .`, revisão por workflow, correções, suíte
   de novo.
5. Push só do branch `m2a`. Disparo manual (`workflow_dispatch`) de
   `windows.yml`, `macos.yml` e `linux.yml` nele, conferindo antes que nenhum
   job publica nada a partir de um branch.
6. **Reabrir o Taskbeat do dono** do mesmo jeito que estava (caminho anotado no
   passo 1), mesmo se algo falhar no meio.
7. Relatório.

## O que cada PR faz (com as mudanças da doc)

### PR-20 `refactor(windows): guardas RAII para GDI, COM e LocalFree` (V3, V4, V5)

**[doc]** O `windows-core` 0.62 já traz `windows::core::Owned<T: Free>`, com
`Free` implementado para `HBITMAP`, `HGDIOBJ`, `HBRUSH`, `HFONT`, `HPEN`, `HRGN`,
`HICON`, `HANDLE` e `HLOCAL`. Por isso o `src/win/guard.rs` fica **só** com o que
o `Owned` não cobre:

| Guarda | Libera com | Observação |
|---|---|---|
| `Dc(HDC)` | `DeleteDC` | O `HDC` não tem `Free` |
| `WindowDc(HWND, HDC)` | `ReleaseDC` | Mesma thread do `GetDC`, então `!Send` |
| `Select(HDC, HGDIOBJ antigo)` | `SelectObject` de volta | **[doc] nova**, ver abaixo |
| `ComInit` | `CoUninitialize` | `!Send`; só se `hr.is_ok()` |

Regras do `Owned` e das guardas:
- **Guarda de seleção.** Um bitmap ainda selecionado num DC faz o `DeleteObject`
  devolver 0 e vazar sem aviso. Ordem de declaração: `WindowDc`, `Dc`,
  `Owned<HBITMAP>`, `Select`. Assim o `Select` cai primeiro e devolve o objeto
  antigo antes do `DeleteObject`.
- **`ComInit`.** O `S_FALSE` conta como sucesso e precisa de `CoUninitialize`.
  O `RPC_E_CHANGED_MODE` é falha e **não** pode receber `CoUninitialize`.
- **Sem `Owned` quando a posse muda de dono.** É o caso dos ícones da bandeja
  (`ICON_SMALL`/`ICON_LARGE`), porque o `Owned` não tem `into_raw`.
- **Ícones compartilhados.** Os de `LoadIcon` e os de `LoadImage` com
  `LR_SHARED` nunca vão para `Owned<HICON>`.
  - **[doc] Bug achado:** o fallback `LoadIconW(None, IDI_APPLICATION)` em
    `tray.rs:113` recebe `DestroyIcon` em `tray.rs:81-82`. Corrigir neste PR.

**Onde aplicar:**
- `webplayer.rs:533` (**[doc]** não é a :530): o `?` do `CreateDIBSection` pula
  o `DeleteDC` e o `ReleaseDC`.
- `webext.rs:505-521`:
  - `Owned::new(HLOCAL(sd.0))`, vivo até o fim de `serve()`, porque o
    `SECURITY_ATTRIBUTES` aponta para ele em todo `CreateNamedPipeW` do laço;
  - **[doc]** o evento `ready` (:508) também não recebe `CloseHandle`, e os
    retornos antecipados pulam a limpeza: usar `Owned<HANDLE>`;
  - `Pipe::io` reaproveita um evento por direção. **[doc]** O `Mutex` passa a
    cobrir também `Write::write` (:436), não só o `write_all` (:441).
- **`ComInit` em todas as threads de produção** (**[doc]** lista completa e
  linhas corrigidas):
  - `lyrics_overlay.rs:552` e `:906`;
  - `overlay.rs:241`, `media.rs:71`, `taskbar.rs:238` e `:275`;
  - `mixer.rs:44` e `:343`;
  - `webplayer.rs:58`, `update/popup.rs:674`, `update/win.rs:19`;
  - `main.rs:157` e `:196`;
  - `setup.rs:461` e `:902`.

  O `shots.rs` é só de teste. **[doc]** Nas threads só de WinRT, o `ComInit` é
  higiene: o `windows-core` já chama `CoIncrementMTAUsage` sozinho.

### PR-22 `perf(windows): menos despertares parado` (D5, D7, V6, V7, A3) — depois do PR-20

**Loopback por evento** (`audio.rs:280-301`). **[doc]** Isso só é sinalizado a
partir do Windows 10 1703 (build 15063).
- Ler a build (`RtlGetVersion`):
  - build ≥ 15063: `AUDCLNT_STREAMFLAGS_EVENTCALLBACK` e espera com timeout de
    500 ms. No silêncio não chegam pacotes, e é daí que vem a economia;
  - mais antiga: o `sleep(10 ms)` de hoje.
- **[doc]** No modo com evento, a doc pede `hnsBufferDuration = 0` e
  `hnsPeriodicity = 0`. Se o `Initialize` falhar, criar um `IAudioClient` novo
  (`Activate`) antes de tentar de novo, porque um segundo `Initialize` dá
  `E_ALREADY_INITIALIZED`. O `process_capture` (:182-189) já usa evento com
  `1_000_000`: alinhar os dois ao contrato e conferir que o mixer por app
  continua funcionando.

**A3, corrigido pela doc:** **não** trocar para MTA. Os objetos do shell
falham ou degradam numa MTA.
- Manter STA e trocar as esperas por `CoWaitForMultipleHandles(COWAIT_DISPATCH_WINDOW_MESSAGES, …)`.
  Na 0.62 ela devolve `Result<u32>`, e o timeout chega como `Err(RPC_S_CALLPENDING)`.
- Com zero handles essa função não serve. Por isso:
  - a thread `mixer-names` (hoje `rx.recv()`) ganha um evento que quem envia
    sinaliza depois do `send`; a thread espera nele e esvazia com `try_recv`;
  - o ramo `handles.is_empty()` de `Watch::wait` (`launchers.rs:323-326`)
    ganha um evento de acordar.

**D7:**
- **[doc]** as chamadas de `keep_on_top` estão em `overlay.rs:1485` e `:1532`, e
  a definição na `:1550`;
- o hwnd da barra fica em cache (`taskbar.rs:74`);
- a reordenação roda em `WM_WINDOWPOSCHANGED`, na ativação ou num timer de 2 s;
- conferir que o widget continua por cima da barra depois de abrir o menu
  Iniciar, a Pesquisa e o painel de notificações.

**V6:** `mixer.rs:332-361`: podar `done` e `asked` contra as sessões vivas a cada
refresh.

**V7:** `vsync.rs:121-177`. **[doc]** Recriar só no `Err` não basta: um par
`(mon, None)` fica em cache para sempre e cai em `DwmFlush` sem dar erro.
- Guardar a factory;
- tentar de novo quando `IDXGIFactory1::IsCurrent()` for `false`, ou a cada 30
  s enquanto o output for `None`.

### PR-21 `fix(windows): assinaturas do SMTC e redesenho a cada 2 s` (V1, V2, D6)

- `media.rs:507` (**[doc]** não é a :506): quando alguma das três assinaturas
  falha, remover as que deram `Ok`.
- `media.rs:482`: **[doc]** a `Session` já é guardada (`media.rs:150`, `:508`);
  falta comparar.
  - O `PartialEq` do windows-rs compara a identidade COM, mas usa
    `cast().unwrap()`, e com `panic=abort` um QI que falhe derruba o app.
  - Escrever um `same_session(a, b) -> bool` com `cast::<IUnknown>().ok()`,
    devolvendo `false` em erro.
  - **Medir antes:** a doc não garante que o `GetSessions` devolva a mesma
    instância entre polls. Se não devolver, a comparação vira "reassinar
    sempre", e aí é melhor comparar AUMID **mais** o `SourceAppUserModelId` e o
    momento do último evento.
- **D6** (`media.rs:126-132`; **[doc]** a versão sobe na `:130`):
  - `media_version` só sobe com `changed`;
  - um `position_version` novo para a posição. **[doc]** Ele precisa ser lido
    pela barra de progresso **e** pelo widget (`overlay.rs:1255-1283`) **e**
    pela letra (`lyrics_overlay.rs:791-800`), senão um seek deixa de corrigir a
    posição;
  - o `media_changed()` da letra também só roda com `changed`.
- **Medição:** redesenhos por minuto com a música pausada. O alvo é zero; se o
  `props_dirty` continuar redesenhando, explicar o motivo no relatório.

### PR-23 `perf: chaves de cache sem alocar e hash sem format!` (D8, D9, D10)

- **[doc]** O `raw_entry` saiu da std no 1.87, e o `Borrow` não serve para uma
  chave em tupla. A chave vira `(u64, font, w, h, align)`, com o hash do texto,
  e o texto real fica no valor para conferir colisões.
  - Arquivos: `text.rs:367,391`, `mac/text.rs:205` e **[doc]** `:234`
    (`mask_wrapped`, que faltava), `linux/text.rs:277`.
- **[doc]** `#[derive(Hash)]` em `Interact` **não compila**: é uma struct
  (`ui.rs:86`) com `f32`, `Option<f32>` e `IconFx { age: [f32; 6] }`. Como
  resolver:
  - guardar o último `Interact` e comparar com `!=`. É o mais simples e não
    aloca;
  - os locais são `mac/notch.rs:734` e `linux/island.rs:538`. O `src/notch.rs:731`
    é teste.
- `notch.rs:451` (`right_wing`): um `Vec` de rascunho passado por quem chama.
- **Teste de alocação:**
  - um `#[global_allocator]` contador só em `#[cfg(test)]`;
  - **[doc]** a contagem tem de ser **por thread** (`thread_local`) e não pode
    dar panic dentro do alocador;
  - mede um quadro do widget parado. Se sobrar alocação fora do escopo (por
    exemplo o `format!` do tempo em `notch.rs:500`), o teste registra o número
    e o relatório explica.

### PR-24 `perf(mac): fim do osascript a cada 3 s e timers o dia todo` (D1, D4, D19-D22)

**`mac/media.rs:205-235`:**
- a reserva por AppleScript só roda se o adaptador nunca publicou nesta sessão,
  ou se o `NSRunningApplication::runningApplicationsWithBundleIdentifier` acha o
  Spotify ou o Music;
- backoff de 3 a 30 s.

**`osascript` com timeout** (`mac/media.rs:659`):
- `spawn` com `stdin(Stdio::null())` e `stdout`/`stderr` em `Stdio::piped()`.
  **[doc]** Sem isso o `spawn` herda os três, e o `-1743` (permissão negada)
  deixa de ser detectado;
- `try_wait` em laço até 3 s, depois `kill()` e **sempre** `wait()`.

**Timers:**
- **[doc]** a tolerância fixa de 0,1 a 0,25 s é maior que o intervalo do OSD
  (0,125 s) e da letra (0,1 s), então só a ilha (`notch.rs:269`, hoje 0) ganha
  tolerância, de 10% do intervalo;
- o timer do OSD vira `Option<Retained<NSTimer>>`: é invalidado com
  `caps_lock_osd = false` e **recriado** no `config_changed`. **[doc]** Um timer
  invalidado não volta, e o `invalidate` roda na thread principal;
- a letra (**[doc]** `lyrics.rs:237`) pausa com a janela escondida.

**D20:** **[doc]** `mac/volume.rs` tem 60 linhas. A gravação fica em
`Volume::set_level` (:40), chamada em `notch.rs:897,986` e `lyrics.rs:643,661`:
- juntar as gravações (no máximo uma a cada 30 ms, e a última sempre vai);
- o UID do dispositivo por `AudioObjectAddPropertyListenerBlock`
  (`mac/audio.rs:313`).

**D19** (a capa base64 comparada por hash e tamanho, sem clonar) e **D21** (o
`refresh()` das configurações pula com `!isVisible`).

**Medição:** processos criados por hora, parado. O alvo é zero. No Mac não há
máquina: a medição fica para o CI (ou como não verificada).

### PR-25 `perf(mac): quadro sem cópias e sem acumular memória` (D2, D3, V8, V9)

- **D3** (`mac/gfx.rs:19`):
  - o `CGDataProvider` recebe o `Vec` com um callback de liberação: uma cópia a
    menos e nenhum `CFData`;
  - o sRGB fica em cache;
  - conferir `px.len() >= w*h`, porque hoje a função é segura e não confere.
- **D2:** **[doc]** os 60 Hz vêm de `schedule()`/`bg_anim()`
  (`mac/lyrics.rs:331-345`). O fundo animado em tela cheia passa a 12 fps.
  - Se compor o texto sobre o último fundo não couber sem reestruturar a
    camada, só reduzir a taxa do redesenho completo e anotar.
- **V8:** `autoreleasepool` (**[doc]** hoje não existe nenhum em `src/mac`):
  - no corpo do laço de `mac/launchers.rs:92-100`;
  - em volta do corpo do `while` de `mac/media.rs:208`, o que cobre também a
    consulta nova do PR-24;
  - em `mac/gfx.rs:92` (`decode_with_nsimage`).
- **V9:** `mac/text.rs:167`: um orçamento de 16 MB, medido em bytes. Conferir
  que a tela de configurações cabe nele.

### PR-26 `perf(linux): X11 com SHM, menos commits e laços que não giram` (D11-D14, V10-V12, A9, A10)

**[doc] Linhas no `release/2.0`:**
- `set_input`: `wayland.rs:458-470`, commit extra na `:468`;
- laço do D-Bus: `media.rs:442-470`;
- kill sem wait: `gfx.rs:207`.

**D11 (X11):**
- buffer guardado na struct;
- feature `shm` do x11rb 0.13.2;
- **[doc]** ter MIT-SHM na lista não garante que funcione (num servidor remoto o
  attach falha): tentar o attach e, em **qualquer** erro, ficar no `put_image`;
- **[doc]** o `ShmPutImage` é assíncrono: o segmento só é reescrito depois do
  `ShmCompletion`. Usar dois segmentos em rodízio.

**D12 (Wayland):**
- a região de entrada passa para dentro do `present`, antes do commit que já
  existe;
- **[doc]** hoje ela entra um quadro atrasada (`island.rs:648`).

**D13 (D-Bus):**
- **[doc]** na queda, o libdbus fecha o socket, e o `media.rs:442` lê o fd uma
  vez só;
- tratar `POLLHUP`, `POLLERR`, `POLLNVAL` e o `Err` do `read_write` como queda,
  e criar outro `Channel`, com backoff;
- **[doc]** o `tray.rs:351` (`conn.process`) também gira a 100%: o mesmo
  tratamento.

**D14:** cache pid→ancestral e timer pausado sem barras visíveis.

**V10:**
- **[doc]** confirmado: o callback do contexto roda antes do unlink;
- chamar `pa_stream_unref` **dentro** do `on_context_state`, depois de limpar os
  callbacks do stream.

**V11:**
- `wait()` depois do `kill`;
- o `xdg-open` esperado numa thread.

**V12:** podar `monitors`.

**A9:**
- `sigaction` pelo `libc`;
- o pipe de wake criado **antes** de instalar o handler;
- no handler, só `write` no pipe.

**A10:**
- o portal numa thread de fundo, com o sinal `SettingChanged`;
- **[doc]** o `ReadOne` só existe a partir da versão 2 do portal: tentar e,
  com erro, usar o `Read`.

**Divisão:** se o diff ficar grande, um commit para X11/Wayland (D11, D12) e
outro para o resto.

### PR-27 `perf(render): blur O(1), pesos sem alocar, FFT sem sqrt` (D15-D18)

**D18:** **[doc] o plano errou a conta.** Com `norm_sqr`:
- é `10·log10`, não `5·log10`;
- o fator `2/window_gain` vai **ao quadrado**;
- o piso passa de `1e-9` para `1e-18`.

A interpolação das bandas estreitas (`dsp.rs:116-121`) deixa de ser equivalente.
Comparar a saída de cada banda contra a versão antiga, com tolerância de 0,1 dB,
num sinal de teste, e ajustar a interpolação para `10·log10` se precisar.

**D16:** `blurred` com soma deslizante em inteiro, usando 8 bits fracionários
entre as passadas.
- **[doc]** O blur atual soma em `f32` sem arredondar entre as 6 passadas e
  trunca no fim.
- Diferença máxima aceita: ±1 por canal contra o atual, num teste.

**D17:**
- `resampled` com os pesos num array plano e buffers reaproveitados;
- antes, confirmar com o `stats` (PR-00) se o destino anima mesmo a cada
  quadro. Se não animar, anotar e só tirar as alocações.

**D15:**
- `lyrics_bg.rs`: **[doc]** o `field()` começa na `:139` e aloca `f` e `out`
  (mais uma chamada a `field()` no crossfade);
- os buffers passam para dentro do `Cache`;
- achar o `sqrt` por pixel em `layer()`/`smooth()` e comparar a distância ao
  quadrado.

**[doc] Benchmarks:** o `fundo_custo` não mede `blurred` nem `resampled`, porque
o `source()` roda fora do trecho cronometrado. Criar um bench para cada, com o
antes e o depois no relatório.

### PR-28 `refactor: APIs desaconselhadas e código duplicado` (A2, A5, A6, A7, A8, V13)

**A2:** `appicon.rs`:
- `SHDefExtractIconW` no lugar do `PrivateExtractIconsW`;
- **[doc]** o `exe_icon` de produção roda na thread de mídia (MTA, via
  `media.rs:584-588`) e na `mixer-names` (STA). O `SHDefExtractIconW` funciona
  nos dois.

**A5:** **[doc]** a i18n só tem pt, en, es e de, então o locale vindo dela não
ajuda o CJK.
- Usar o `GetUserDefaultLocaleName` no `CreateTextFormat` (`text.rs:252`), que
  é o que decide o fallback de fontes.

**A6:**
- antes de apagar `lyrics/http_win.rs`, levar para o `http::Response` o
  `retry_after` (`WINHTTP_QUERY_RETRY_AFTER`, `http_win.rs:46`), que
  `lyrics/fetch.rs:123` usa no 429, e os timeouts menores da letra;
- **[doc]** o limite de tamanho passa a ser conferido **durante** a leitura, não
  depois do `ReadData`.

**A7:** **[doc]** o `open -b` está em `mac/launchers.rs:73-85`. Trocar por
`NSWorkspace openApplicationAtURL:configuration:completionHandler:`, com
`URLForApplicationWithBundleIdentifier`.

**A8:** **[doc]** a checagem de versão do `activate()` já está certa
(`mac/compat.rs:103-112`). **Nada a fazer.**

**V13:** `lyrics/cache.rs`:
- `prune()` também ao gravar;
- **[doc]** o `get()` (:133-136) decodifica sem conferir a linha `#key`: passar
  a conferir.

## Pronto (definição desta etapa)

- [ ] **Suíte inteira verde, uma por vez na máquina, nesta ordem:**
  1. `cargo test --locked` e `--release` no Windows;
  2. clippy no Windows e no `aarch64-apple-darwin`, **sem aviso novo**;
  3. WSL `cargo test --locked` em debug e release;
  4. CI do `windows.yml`, `macos.yml` e `linux.yml` por dispatch no `m2a`.
- [ ] **`docs/medicoes/2.0-m2a.md`** com antes e depois. No Windows:
  - CPU parado, tocando, com o card aberto e com o mixer aberto;
  - despertares por segundo;
  - handles do kernel, GDI e USER;
  - working set.

  Mais redesenhos por minuto pausado (PR-21). No Linux, o mesmo pelo WSL. No
  Mac, o que o CI conseguir medir ou "não verificado".
- [ ] **Benches:** `fundo_custo`, mais os novos de `blurred` e `resampled`, com
      o antes e o depois.
- [ ] O **Taskbeat do dono reaberto** no fim, no mesmo caminho.
- [ ] `graphify update .` no fim.
- [ ] **Docs:**
  - `docs/historico/<área>.md` atualizado;
  - o `CLAUDE.md` com as regras novas: `Owned<T>` e as guardas, a ordem do
    `Select`, STA com `CoWaitForMultipleHandles` (nunca MTA para o shell),
    `same_session` sem `unwrap`, contagem de alocação por thread, o `osascript`
    com `Stdio`;
  - este plano copiado para `docs/etapas/`, e as linhas corrigidas aplicadas
    nos dois planos gerais.
- [ ] **Commits:** um por PR (`fix`/`perf`/`refactor`), `ci` para o toolchain,
      `docs` com `[skip ci]`, todos com `Co-Authored-By: Claude Opus 5.5
      <noreply@anthropic.com>`.
- [ ] **Revisão:** `Workflow` com 4 revisores e até 3 verificadores por achado,
      com as mesmas lentes da etapa 1:
  1. unsafe/FFI e recursos por sistema;
  2. panics de dados externos e compatibilidade da config;
  3. consumo parado e por quadro;
  4. regra de negócio.

  Os revisores não rodam testes.
- [ ] **Relatório** com:
  - o que mudou por PR;
  - a tabela de medição;
  - os achados corrigidos e os descartados;
  - o que não foi verificado;
  - o nome e o hash do branch;
  - os resultados do CI.

## Fora do escopo

- **A 2b e a 2c:** `[lints]`, `rust-version`, `SAFETY`, rustfmt e a divisão de
  arquivos.
- **A 1.4.3:** bump, tag e o PR da `hotfix/1.4.3` (seguem esperando o dono).
- **Publicação:** merge, PR aberto, avanço da `release/2.0` e release.

## Doc consultada

Consulta de 28/11/2026, feita por 5 pesquisadores e 1 crítico, na doc oficial e
no fonte local das versões do `Cargo.lock`. Abaixo, só o que o crítico
confirmou.

| PR | Fonte | O que ela diz | Efeito |
|---|---|---|---|
| 20 | `windows-core-0.62.2/src/handles.rs:13-33`; `windows-0.62.2` `Gdi/mod.rs:5283,5414`, `WindowsAndMessaging/mod.rs:3968`, `Foundation/mod.rs:5297,5494` | `Owned<T: Free>` com `Free` para HBITMAP, HGDIOBJ, HICON, HANDLE e HLOCAL; o HDC não tem | `guard.rs` só com `Dc`, `WindowDc`, `Select` e `ComInit` |
| 20 | [DeleteObject](https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-deleteobject), [SelectObject](https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-selectobject) | falha se o objeto ainda estiver selecionado num DC; "replace a new object with the original" | a guarda `Select` e a ordem de declaração |
| 20 | [DestroyIcon](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-destroyicon) | "Do not use this function to destroy a shared icon" | o bug em `tray.rs:81-82,113` |
| 20 | [CoInitializeEx](https://learn.microsoft.com/en-us/windows/win32/api/combaseapi/nf-combaseapi-coinitializeex); `windows-core-0.62.2/src/imp/factory_cache.rs:87-95` | o `S_FALSE` também precisa ser balanceado; o WinRT já chama `CoIncrementMTAUsage` | `ComInit` com `is_ok()` |
| 20 | [ReleaseDC](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-releasedc), [CreateCompatibleDC](https://learn.microsoft.com/en-us/windows/win32/api/wingdi/nf-wingdi-createcompatibledc) | mesma thread do `GetDC` | guardas `!Send` |
| 20 | [ConvertStringSecurityDescriptorToSecurityDescriptorW](https://learn.microsoft.com/en-us/windows/win32/api/sddl/nf-sddl-convertstringsecuritydescriptortosecuritydescriptorw), [LocalFree](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-localfree), [ReadFile](https://learn.microsoft.com/en-us/windows/win32/api/fileapi/nf-fileapi-readfile) | "call the LocalFree function"; o ReadFile zera o evento ao começar | `Owned<HLOCAL>` vivo durante `serve()`; evento reaproveitado |
| 21 | `windows-core-0.62.2/src/unknown.rs:49-62` | a identidade COM se compara por QI de `IUnknown`; o `eq` usa `cast().unwrap()` | `same_session` com `.ok()` |
| 22 | [Loopback recording](https://learn.microsoft.com/en-us/windows/win32/coreaudio/loopback-recording), [IAudioClient::Initialize](https://learn.microsoft.com/en-us/windows/win32/api/audioclient/nf-audioclient-iaudioclient-initialize) | loopback por evento só a partir do Windows 10 1703; buffer e periodicidade 0 no modo compartilhado com evento | conferir a build; `sleep` como reserva; `Activate` novo se falhar |
| 22 | [KB 287087: shell em MTA](https://learn.microsoft.com/en-US/troubleshoot/windows/win32/shell-functions-multithreaded-apartment), [CoWaitForMultipleHandles](https://learn.microsoft.com/en-us/windows/win32/api/combaseapi/nf-combaseapi-cowaitformultiplehandles) | o shell falha em MTA; o CoWait bombeia mensagens | STA e `CoWait`, com evento de acordar |
| 22 | `origin/release/2.0:src/vsync.rs:121-177` | `(mon, None)` fica em cache para sempre | `IsCurrent` ou nova tentativa a cada 30 s |
| 23 | [Hash](https://doc.rust-lang.org/std/hash/trait.Hash.html); rust-lang/rust#138425 | o `f32` não implementa `Hash`; o `raw_entry` saiu no 1.87 | comparar `Interact` com `!=`; chave u64 |
| 23 | [GlobalAlloc](https://doc.rust-lang.org/std/alloc/trait.GlobalAlloc.html) | o `thread_local` é seguro no alocador; dar panic nele é UB | contador por thread, sem panic |
| 24 | [Command](https://doc.rust-lang.org/std/process/struct.Command.html) | "Defaults to inherit when used with spawn" | `Stdio` explícito e `wait()` depois do `kill` |
| 24 | [Timer](https://developer.apple.com/documentation/foundation/timer), [invalidate()](https://developer.apple.com/documentation/foundation/timer/invalidate()) | "Once invalidated, timer objects cannot be reused"; invalidar na thread que criou | `Option<Retained<NSTimer>>` recriado no `config_changed` |
| 26 | [MIT-SHM](https://xorg.freedesktop.org/archive/X11R7.7/doc/xextproto/shm.html); `x11rb-0.13.2/Cargo.toml:119` | pode estar "running over the net"; ShmPutImage é assíncrono; a feature `shm` existe | attach com reserva; dois segmentos e `ShmCompletion` |
| 26 | [dbus-transport-socket.c](https://gitlab.freedesktop.org/dbus/dbus/-/blob/master/dbus/dbus-transport-socket.c); `dbus-0.9.12/src/channel` | na queda o socket é fechado e o watch some | `POLLNVAL`/`Err` contam como queda e geram um `Channel` novo; também em `tray.rs:351` |
| 26 | [pulse context.c](https://github.com/pulseaudio/pulseaudio/blob/master/src/pulse/context.c) | o `state_callback` roda antes do `context_unlink` | `unref` dentro do `on_context_state` |
| 26 | [portal Settings](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Settings.html) | o `ReadOne` só desde a versão 2 | tentar o `ReadOne`; com erro, `Read` |
| 27 | `num-complex-0.4.6/src/lib.rs:146-151`; `origin/release/2.0:src/dsp.rs:103-128` | `norm_sqr` = \|c\|² | `10·log10`, fator ao quadrado, piso `1e-18` |
| 27 | `origin/release/2.0:src/lyrics_bg.rs:358-385`, `src/render.rs:207-252` | o bench não mede `blurred` nem `resampled` | benches novos |
| 28 | `origin/release/2.0:src/lyrics/http_win.rs:46,59`; `src/lyrics/fetch.rs:123`; `src/i18n.rs:26-35` | o `retry_after` é usado no 429; a i18n não tem CJK | levar o `retry_after`; `GetUserDefaultLocaleName` |
| 0 | [Rust releases](https://blog.rust-lang.org/releases/) | o 1.100.1 saiu em 27/11/2026 | toolchain 1.100.1 |

**O que ninguém conferiu (a sessão de implementação mede, testa ou registra
como não verificado):**
- se o soak ou o `stats` medem GDI;
- se o redesenho chega mesmo a zero com a música pausada;
- se o SMTC devolve a mesma instância de `Session` entre polls;
- se o `keep_on_top` por evento mantém o widget por cima;
- a poda do V6;
- a viabilidade de compor só o texto sobre o fundo no Mac (D2);
- o orçamento de 16 MB no Mac;
- o cache pid→ancestral do D14;
- se o XWayland do GNOME tem MIT-SHM;
- o `resampled` animado (D17);
- o `sqrt` por pixel (D15);
- o A7 e o V13 em detalhe.
