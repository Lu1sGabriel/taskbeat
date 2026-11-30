# Etapa 2c (PR-34 a PR-39): relatório parcial da sessão de implementação

- Branch `m2c` = `239b0e1e9b31b73ee4dd871df8e8d19885381144` (de `1004ef8`, 19 commits). Só push do `m2c`; sem PR, merge, tag.
- **Commit A (rustfmt): `cc0f83f1c103e96aed097efe62df75b20c9c902f`** (pai `4d0ae7b`, o plano). Commit B: `3a3b1e2`.
- CI por dispatch no `239b0e1`, verde: Windows 46298274800, macOS 46298277367 (job `release` pulado), Linux 46298280351.
  https://github.com/Lu1sGabriel/taskbeat/actions/runs/46298274800 · /46298277367 · /46298280351
- Taskbeat do dono: pid 2056 e host 24536 abertos o tempo todo. Soak NÃO rodou.

## O que mudou
| Item | Commit | O quê |
|---|---|---|
| PR-34 | cc0f83f, 3a3b1e2 | rustfmt (72 arquivos + rustfmt.toml); blame, `cargo fmt --all --check` no linux.yml, regra do merge commit |
| PR-36 | 9d39798 | `ui/{mod,theme,parts,layers,icons,widget,card,mixer,osd,hit}` |
| PR-37 | c086039 | `overlay/{mod,window,acrylic,frame_loop,flyout,input}` |
| PR-38 | 3af0429 | `lyrics_overlay/{mod,window,input,draw}` |
| PR-35 | 7e5f8bf | `settings/{mod,model,window,layout,pages,preview,frames,input,search,lyrics_page,controls}` |
| PR-39 | 72edd3d, 47c55ab, 5ca30f3, 8300a3d, c8ccf63, 5310343, 8d95289, 7c5746a | DrawCtx/Ink e structs nomeados; `too_many_arguments` volta ao padrão (só o `mixer.rs` com allow) |
| Soak | 57d32e3 | LOCALAPPDATA isolado; crash.log copiado antes de apagar (e o mesmo no .sh: XDG_STATE_HOME temporário) |
| Revisão | 54997ae | 3 cabeçalhos de seção (só comentários) |
| Docs | 577c495, 239b0e1 | histórico, CLAUDE.md, planos gerais, `docs/medicoes/2.0-m2.md` |

Desvios (juntar/separar arquivos, como o plano permite): `ui/theme`, `ui/parts`, `overlay/flyout`, `lyrics_overlay/input`, `settings/frames` a mais. O `Surface` ficou inteiro em `overlay/acrylic.rs` com `posed`, `capture_backdrop` e os cartões simples, porque `update_osd` lê os campos dele: assim nenhum campo abre. Comentários que citavam `ui.rs`, `settings.rs` etc. passaram a citar o módulo.
Duas decisões minhas além da letra do plano: `glyph` e `text_center` (7 argumentos) também viraram DrawCtx/Ink; o `.sh` do soak recebeu a mesma correção do `.ps1`.
Contagem de `too_many_arguments` (force-warn) na base: Windows 57, **Mac 35** (o plano dizia 34), Linux 25. Agora 0, 0, 0.

## Provas
1. **Formatação:** `cargo fmt` sobre o pai do A (árvore em LF, `git archive`) = árvore do A. Arquivo ruim do Windows, do Mac e do Linux derruba o `--check`, um por vez. `git blame` do `ui.rs` com o arquivo de revs: 164 linhas do A → 0.
2. **Mover:** comparação por itens e tokens (sem espaços, vírgula final, `pub(super)`, `use`, `mod`, `//!`). Sobra, inteira: cabeçalhos repetidos (`impl CLayout` +2, `WLayout` +1, `Overlay` +4, `St` +3, `Ui` +8; `mod tests {` +3/+1/+3; `use super::*` +3/+3), um `use crate::config::Config` que saiu do teste do `ui`, e o comentário de `Key::Lyrics` no `settings` (citava `settings_lyrics.rs`). Fora da conta: `#[path]` (2) que saíram, `#[cfg_attr(target_os="linux", allow(unused_imports))]` no reexporte do osd, `//!` e comentários com nome de arquivo. SAFETY e `unsafe` por arquivo: iguais (60/60, 45/45, 24/24). `pub(crate)`: nenhum novo além do `pub(crate) use acrylic::*`.
3. **Pixels:** Windows local, 26 testes de captura (bem além dos 5 do CI), 126 arquivos + 11.152 hashes de um arnês fora do git (configs sorteadas de widget, card, barras, OSD, "A seguir", letra, guias, ilha; prévias; janela de configurações; instalador; menu). Referência duas vezes: tudo determinístico. Depois × antes: tudo igual, byte a byte. Sensibilidade: 7 trocas de argumento plantadas numa cópia, as 7 apareceram (menu, instalador, OSD, letra, ilha, widget, prévia). Linux (WSL): 18 de 18 iguais. CI: windows-shots 24/24, linux-code-shots 11/11, Mac desenhadas pelo código 15/15 iguais. As ao vivo do Mac variam entre duas bases; comparei à vista 3 pares (caps, configurações, visualizador): iguais fora relógio e barras.
4. **Custo:** 5 rodadas: +1,0 a +6,2% no card, A/A até 5,2%. Um ponto passava do A/A; medi mais. 40 rodadas: +0,8 a +3,0% (A/A 0,7%). 25 rodadas com binários compilados igual: código EQUIVALENTE (só fmt; só mover; base + testes) varia de −2,7 a +3,9%; o resultado final fica em −2,1 a +2,6%. Nada atribuível à etapa. Alocações: ilha 0→0, card da ilha 7→7, widget 2→2.
5. **Binário:** 3.816.960 → 3.823.616 bytes.
Suíte no código final, uma por vez: Windows 176/176 debug e release (base 176); WSL 121/121 debug e release (base 121); clippy com `CARGO_BUILD_WARNINGS=deny` sem aviso no Windows, `--features e2e`, `aarch64-apple-darwin` e Linux; `cargo fmt --check`. `graphify update .` feito (fora do git).

## Revisão (Workflow: 4 lentes, 3 verificadores por achado, só leitura; 13 agentes)
unsafe 0 achados, argumentos 0 (cerca de 490 chamadas lidas), consumo 0, "só moveu" 3, os três baixos e confirmados, corrigidos: CLAUDE.md dizia que o `s` é sempre a escala do `tr`; cabeçalhos "entrada"/"utilidades" fora do lugar; o histórico descrevia a prova 2 com menos do que ela mostra. Descartados: nenhum. O commit 54997ae só mexe em comentários, então não teve revisor próprio.

## Bugs e pendências deixados
- `soak-local.ps1` recusa rodar com qualquer processo `taskbeat`: o host da extensão (24536) é um `Taskbeat.exe` e continua depois do "Sair". **Lido no código, não executado.** Ver abaixo.
- Nenhum bug do app encontrado. Os conhecidos do plano continuam.

## Não verificado
- Windows em execução (overlay, letra, configurações com janela de verdade, hooks, arrasto): Taskbeat do dono aberto.
- Quadros reais do overlay com animação (`posed`, dicas do card em janela), o pop-up só com as capturas dele; desenho da faixa do instalador que anda com o relógio (fora do hash).
- Mac: prévia do Caps Lock nas configurações (`osd_preview`, sem captura: a `live-settings-caps` do CI mostra a aba Visualizador, já era assim na base) e as demais capturas ao vivo. Mac e Linux só no CI e no WSL.
- Soak.

## O que falta para o soak
1. **Decisão:** com o host da extensão aberto, o script para em "já há um Taskbeat aberto". Opções: (a) trocar a conferência pelo mutex `Local\Taskbeat.SingleInstance` (1 linha, commit próprio + revisor); (b) o dono fechar o navegador, o que também evita o host se ligar ao app do soak. A (a) não foi feita: passava das duas correções pedidas.
2. Hora do dono; "Sair" do Taskbeat dele; `cargo build --release --locked` no worktree (o script usa `target\release`) e o exemplo `ci_player`; no WSL, build do mesmo hash.
3. Linux: `tools/soak-local.sh` no WSL (não executado nesta etapa).

## O que o app em `target\release` escreve fora das pastas isoladas (lido no código)
- **Registro:** nada. `set_autostart` só na primeira execução (`login_default_applied = true` no config do soak impede) ou por clique; extensão, "Apps instalados" e `Run` só pelo instalador ou por `update::install::after_start`, que sai na hora quando o exe não é o instalado (`installed_dir()` compara com `InstallLocation`).
- **Disco:** config, `update.toml`, `update.log`, `stats.log`, `crash.log` e as letras da pessoa em `APPDATA` (isolado); cache de letras e downloads em `LOCALAPPDATA` (isolado agora); `TASKBEAT_LOG` na pasta de saída (**pode ter títulos** da música que o dono tocar: o log detalhado liga junto). `%TEMP%`: "Taskbeat - licencas.txt" só por clique; o WAV do player, apagado no fim. Pasta `extension` ao lado do exe: só por clique.
- **Rede:** `update_check = false`; letra desligada por padrão (o LRCLIB só com ela ligada).
- **Sistema:** mutex `Local\Taskbeat.SingleInstance`; pipe `\\.\pipe\Taskbeat.Extension.<sessão>` e o evento dele (o host do dono se liga ao app do soak); hook de teclado (só olha Caps e Num Lock; o aviso de Caps vem ligado por padrão, então o do soak o instala); atalho global da letra (`RegisterHotKey`); janela por cima da barra (dona: a barra); captura de loopback. Volume, mudo, saída de áudio e botões do player só por clique ou tecla.

## Artefatos (scratchpad, some na limpeza)
`C:\Users\USUARIO\AppData\Local\Temp\claude\90f94976d6755c15\c9eabeec-42c1-4ec8-af02-f5a20473c808\scratchpad`: shots/ (base1, base2, fin, mut), shots-linux/, ci/, harness/, split.py, cmpmove.py, conv.py, cost*.py.

## Atualização: conferência pelo mutex (resposta "Conferir pelo mutex")
- `m2c` = `965fb8d3160c8d39f9b872bfd1878e2bb437ec1c` (`ff73f3b` fix do `.ps1` + docs). Nenhum `.rs` mudou desde o `239b0e1`; a suíte local não foi repetida. Isto substitui a pendência e o item 1 de "O que falta para o soak".
- CI verde no `965fb8d`: Windows 46323408188, macOS 46323410998 (release pulado), Linux 46323413562.
- Testado sem abrir o app: com o Taskbeat aberto o script recusa; com um nome de mutex que não existe, passa da conferência e para no exe inexistente. O caso real (app fechado e só o host aberto) não foi executado.
- Revisor próprio: nada que bloqueie. Cuidado de privacidade: o `taskbeat.log` do soak é detalhado e pode ter títulos e abas do dono (o host se liga ao app); rodar com `-Out` fora do repositório. Com `-Minutes 60` uma conexão do host no meio pode dar falso "FALHOU" em threads; em 480 min, não.

## Soak, 29/11/2026 21:55: começou por engano meu e foi parado (não vale)
- **Erro:** o argumento `-Ensaio` se perdeu no meu script de lançamento, e o invólucro rodou de verdade, antes da referência e do ensaio que a instrução mandava fazer primeiro.
- **Efeito:** 21:55:49 Taskbeat do dono (2056) fechado pelo "Sair"; soak no ar, com o acorde do player saindo pelas caixas; 21:58:00 "Sair" só para o app de teste (o "app fechou sozinho" dos resumos é isso); 21:58:01 o invólucro reabriu o instalado sem argumentos (37212). WSL parado às 22:00, com a saída de som dele de volta ao padrão.
- **Conferido:** 1.4.2; `config.toml`, `update.log`, chaves, `Run`, "Apps instalados", exe e extensão iguais; só o `update.toml` mudou (a abertura procurou atualização). A referência é das 21:57:53, com o app do dono já fechado: não há retrato de antes de fechar, mas as datas desses arquivos são de 26 a 28/11.
- **Host:** 24536 continuou aberto, e com só ele aberto o script começou (o caso do mutex que faltava executar).
- **Depois:** o invólucro é ensaio por padrão (só vale com `-Valendo`), e o ensaio passou.
- **Pergunta aberta:** o player toca um acorde contínuo (20% dele, volume do Windows em 100%, sem mudo): 8 h audíveis, sem aviso ao dono. O WSL usa saída nula.
- Pronto: binários de release do `965fb8d` (Windows e WSL), na tomada (suspensão e hibernação em 0), 290 GB livres, saída em `C:/Users/USUARIO/taskbeat-soak-2c`.

## Soak de 8 h (29 para 30/11): resultado

- **Windows, 22:48:46 a 06:48:46: reprovou.** Working set 1,015 MB/h (limite 1). Passaram: privada 0,217 MB/h, handles -0,084, GDI 0, USER -0,017, threads -0,014. Sem fechamento, sem `crash.log`. Limite intacto, nada repetido. Detalhe em `docs/medicoes/2.0-m2.md`.
- **WSL, 23:04:10 a 07:04:14 (tentativa única): passou.** RSS 0,048 MB/h, descritores e threads 0. Limpeza conferida às 07:04: sem taskbeat, ci-mpris, paplay ou Xvfb; a saída padrão voltou ao RDPSink e não sobrou módulo nulo. A primeira leitura do som logo depois deu `Connection refused`; a seguinte respondeu (causa não medida).
- **Dono reaberto** às 06:48:47 (pid 2700), sem argumentos, 1.4.2. Igual ao `referencia-antes.txt`, fora `update.toml` (06:49:27, seis segundos depois do meu primeiro retrato; gravação normal de abertura), o processo e o espaço em disco. O host 24536 segue aberto.
- **Queda de CPU 22:53 a 22:59:** causa não medida (widget visível, log andando; a extensão reconectou às 22:53:51; mudança de relógio de 0 ms às 22:53:10).
- Os dois rodaram juntos de 23:04 a 06:48.
- **Dono:** tirar o mudo do Windows (ainda ligado às 07:04). Decidir se apaga `C:/Users/USUARIO/taskbeat-soak-2c` (o `run/win/taskbeat.log` pode ter títulos e abas).

## Comparação do soak com a base `1004ef8`: preparada (30/11), sem hora

- **Critério** registrado antes de rodar: `a01e107` (m2c, enviado). Leitura minha do combinado: "crescendo" = privada das últimas 4 h de 0,1 MB/h ou mais, e vence as outras linhas.
- **Binários:** worktree `m2c-soak-base` (detached em 1004ef8, só local), `target/release/taskbeat.exe` a809782915e7d83c, 3.816.960 bytes (o mesmo tamanho já registrado para a base); WSL `~/m2c/soak-src-base`, c76e95928ca86ec2. O `ci_player` usado é o mesmo arquivo da execução do m2c (3b3b83452ef130a4); o da base foi compilado do mesmo fonte e tem outro hash.
- **Scripts:** `C:/Users/USUARIO/taskbeat-soak-2c/base/scripts` (`involucro.ps1`, `lancar-valendo.ps1`, `soak-wsl-base.sh`, `amostrador.ps1`, `esperado.json`). Saída do valendo em `base/run` (ainda não existe) e `~/m2c/soak-out-base`. A saída do WSL do m2c foi copiada para `run-wsl/soak-out`.
- **Ensaio** `base/ensaio-121613`: nada fechado, referência gravada com o dono aberto, WSL pronto antes do Windows, vigia ok, amostrador ok; pasta já usada e hash errado são recusados.
- **Para lançar (só com a hora do dono):** `pwsh -File C:/Users/USUARIO/taskbeat-soak-2c/base/scripts/lancar-valendo.ps1`. Se o Windows não estiver mudo, ou o WSL não ficar pronto, para sem fechar nada.

## Investigação do working set (30/11): sem correção

Resumo em `docs/medicoes/2.0-m2.md`. Mecanismo do primeiro degrau reproduzido (releitura da lista de apps a cada 30 min depois do trim único); igual na `1004ef8`; sem vazamento. Degraus das 02:24 e 04:29 sem causa. Brutos em `C:/Users/USUARIO/taskbeat-soak-2c/invest` (r1 a r5, `composicao.ps1`, `patch.py`, `app-inv.exe`; a cópia do código com as sondas não vai para o git). O amostrador da noite passou a gravar `amostrador-composicao.csv`; ensaio repetido em `base/ensaio-125004`, nada fechado. Binário da execução do m2c guardado em `taskbeat-m2c-965fb8d.exe`.
