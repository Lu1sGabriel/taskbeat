# Histórico: CI

## 1.4.3 (branch `hotfix/1.4.3`, etapa 1)

**PR-02 `test(ci): job de soak de 5 h 30 e soak local de 8 h`**
- `.github/workflows/soak.yml`: só `workflow_dispatch`, que aparece apenas com
  o arquivo na `main`; por isso vai junto com a 1.4.3. Matriz Windows, macOS e
  Ubuntu com `fail-fast: false`, `timeout-minutes: 350`,
  `permissions: contents: read` e o log sempre enviado (`if: always()`).
  - Input `alvo` (padrão `v1.4.2`): o ref compilado e testado. Os scripts e os
    players de teste vêm do ref do próprio workflow (checkout em
    `ferramentas/`).
  - Input `minutos` (padrão 330 = 5 h 30), passado por variável de ambiente.
    O script para de medir 8 min antes do timeout do job (`SOAK_DEADLINE`),
    para a análise e o envio do log caberem.
  - **5 h 30**, não 8 h: um job hospedado tem limite de 6 h, e quebrar em
    vários jobs zeraria o processo a cada um. As 8 h contínuas são locais.
- `tools/soak-local.ps1` e `tools/soak-local.sh`: o mesmo teste no CI e numa
  máquina sua. Rodam o **binário de release** (os testes ignoram o
  `panic = "abort"`). Uma amostra a cada 5 min; falha se o app fechar sozinho
  ou se a regressão linear, depois de 30 min de aquecimento, passar de 1 MB/h,
  10 handles/h (kernel, GDI e USER no Windows; descritores no Unix) ou
  1 thread/h. Com menos de 6 amostras depois do aquecimento o resultado é
  "inconclusivo". A config é limpa e não procura atualização nem liga o
  "abrir ao iniciar". `-AttachPid`/`--pid` só mede um processo já aberto.
- `tools/proc-sample.ps1`: as três contagens do Windows (handles do kernel
  com `Refresh()`, GDI e USER por `GetGuiResources` com `GetLastError`), com
  `PROCESS_QUERY_LIMITED_INFORMATION`. O PR-00 reaproveita.
- `examples/ci_player.rs`: toca um WAV em loop pelo `MediaPlayer`, que aparece
  no SMTC (conferido localmente com o `smtc_probe`). As features
  `Media_Core`/`Media_Playback` são só `dev-dependencies`: o binário de
  release não muda.
- No Mac o soak usa o `.app` do `build-macos.sh` (que faz `cargo build
  --release`), porque o adaptador do Tocando Agora vem dentro dele. No Linux,
  Xvfb (X11) com `dbus-run-session` e o `ci-mpris.py`.

**Correção da revisão:** o `soak-local.sh` matava só o processo do player. O
`ci-mpris.py` não trata SIGTERM, e o laço `while true; do paplay …; done` que
ele abre ficava órfão, tocando. O `pkill -x paplay` também matava qualquer
`paplay` da pessoa. Agora o script mata a árvore do player (o pai primeiro) e
mais nada.

**Correção da revisão do M0:** o `soak-local.ps1` mata o `ci_player` à força, e
o player não chegava a apagar o WAV dele (~1,9 MB em `%TEMP%` por soak). Agora o
script apaga o arquivo.

**Não verificado:**
- o soak hospedado (precisa do arquivo na `main` para o `workflow_dispatch`);
- se o runner do Windows, sem placa de som, deixa o `MediaPlayer` tocar. Se
  não deixar, o script registra e o soak mede o app parado.

## 2.0 (branch `release/2.0`, etapa 1, M0)

**PR-01 `ci: toolchain fixo, permissões, testes em debug e cargo-deny`**
- `rust-toolchain.toml`: `1.100.0`, perfil `minimal`, com `clippy` e
  `rustfmt`. Os três workflows trocam `rustup update stable`/`rustup default
  stable` por `rustup toolchain install` e `rustc -V`, antes do cache. Nada de
  `RUSTUP_TOOLCHAIN`, que passaria por cima do arquivo.
- `permissions: contents: read` no topo do `windows.yml` e do `linux.yml` (o
  `macos.yml` já tinha; o job `release` dele continua pedindo escrita só para
  anexar o .dmg). `windows.yml` também em `push: main`.
- `cargo test --locked` em debug antes do `--release`, e
  `cargo clippy --all-targets --locked` só reportando (sem `-D warnings`). O
  `timeout-minutes` dos jobs de build subiu de 40 para 60, por causa da
  segunda compilação.
- `cargo-deny` só no `linux.yml`, num job próprio (a action é Docker e não
  roda no Windows nem no Mac), com a matriz `advisories` (com
  `continue-on-error`) e `bans licenses sources`. `deny.toml`: as licenças
  exatas do lock (MIT, Apache-2.0, Apache-2.0 WITH LLVM-exception, Zlib,
  Unlicense, Unicode-3.0), `unknown-registry`/`unknown-git = "deny"` e o
  `[graph]` sem `targets`.
- `build-linux.sh`: `cargo build --release --locked`; o appimagetool 1.9.1 e o
  runtime type2 `20251108` em URL fixa, conferidos pelo sha256 (tirados
  baixando uma vez; o do runtime bate com o do plano), e `--runtime-file`
  para o appimagetool não baixar o runtime "continuous".
- `.github/pull_request_template.md` com o checklist da seção 0.3 do plano.

## 2.0 (branch `m2a`, etapa 2a, M2)

- `rust-toolchain.toml`: 1.100.1 (27/11/2026).

## 2.0 (branch `m2b`, etapa 2b, M2)

- Clippy falha com qualquer aviso nos três workflows: `CARGO_BUILD_WARNINGS:
  deny` (o `build.warnings` do Cargo, estável desde a 1.97) **só** no passo, com
  `--keep-going`. Um `RUSTFLAGS=-D warnings` recompilaria tudo.
- `[lints]` no `Cargo.toml`: `unsafe_op_in_unsafe_fn = deny`,
  `undocumented_unsafe_blocks`, `unnecessary_safety_comment`,
  `unchecked_time_subtraction`. Blocos sem `SAFETY`: Windows 336, Mac 96 e
  Linux 82 (com os `unsafe impl`) antes; 0 nos três depois.
- Código morto: saiu o `allow` do crate inteiro.

## 2.0 (branch `m2c`, etapa 2c, M2)

**PR-34 `style: cargo fmt`** em dois commits:
- `cc0f83f`: só o `rustfmt.toml` (`max_width = 160`, `use_small_heuristics =
  "Max"`, as duas estáveis) e a saída do `cargo fmt` (72 arquivos). Conferido
  numa cópia: o `cargo fmt` sobre o pai dele dá a mesma árvore.
- `3a3b1e2`: `.git-blame-ignore-revs` com o hash completo do primeiro,
  `cargo fmt --all --check` num passo só do `linux.yml` e a regra do merge commit.
  Um arquivo desformatado de propósito (do Windows, do Mac e do Linux) derrubou o
  comando, um por vez.

**`too_many_arguments` volta a valer** no `[lints]`: o CI cobra.

**Soak local:** o `LOCALAPPDATA` também vai para a pasta temporária e o
`crash.log` é copiado antes de ela ser apagada. No `soak-local.sh`, o
`XDG_STATE_HOME` (onde fica o `crash.log` do Linux) passa a ser temporário, e o do
Mac tem a mesma cópia.

**Soak local, instância:** a conferência de "já há um Taskbeat aberto" passa do nome do
processo para o mutex da instância única (`ff73f3b`). O host da extensão do navegador
também é um `Taskbeat.exe` e continua aberto depois do "Sair": o soak recusava começar.
Testados sem abrir o app: com o Taskbeat aberto recusa; sem o mutex, segue.

**Ao rodar:** o host da extensão se liga ao app do soak, e o `taskbeat.log` (detalhado)
pode ter títulos e abas da pessoa. Passe `-Out` para uma pasta fora do repositório (o
`soak-out/` não está no `.gitignore`).
