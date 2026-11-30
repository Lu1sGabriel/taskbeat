# Taskbeat 2.0: como continuar

Documento de passagem, escrito em 30/11/2026, antes de o computador do dono ser
formatado. **Quem assume lê este arquivo inteiro primeiro**, depois o `CLAUDE.md` e o
plano da etapa em curso.

Marcas: **[conferido]** = refeito ou lido pela sessão que conduzia; **[relato]** = dito
pela sessão que implementou, sem ser refeito; **[dedução]** = ninguém mediu.

## 1. Em uma página

- **Este branch, `continuacao/2.0`, junta tudo o que já foi feito na 2.0**: etapas 1, 2a,
  2b, 2c e a parte pronta da 3a, mais o protótipo do movimento (só em teste), os
  relatórios, as pesquisas e as amostras do soak.
- É uma **linha reta** sobre o `m3a`, e o `m3a` contém todos os outros branches do
  projeto [conferido].
- A versão continua `1.4.2` no `Cargo.toml`. Nada da 2.0 foi publicado.
- **Duas coisas esperam o dono:** aprovar o movimento por estilo (3a) e aceitar a 2c
  depois do soak de comparação.
- **O dono ainda não aceitou a 2c nem o resultado da 3a.** Juntar tudo aqui não é aceite.

## 2. Branches

| Branch | Commit | O que é |
|---|---|---|
| `main` | `a93cea3` | 1.4.2 publicada |
| `hotfix/1.4.3` | `4621d3b` | correções urgentes, pronta; **não lançada**, espera o dono |
| `release/2.0` | `1004ef8` | etapas 1, 2a e 2b, aceitas |
| `m2a`, `m2b` | `e801524`, `1004ef8` | históricos, já na `release/2.0` |
| `m2c` | `4926885` | 2c: código conferido, **sem aceite** |
| `m3a` | `c463fc7` | 3a: PR-40, 42 e 41a prontos; PR-41b parado no protótipo |
| `continuacao/2.0` | ponta deste branch | `m3a` + protótipo + documentação da passagem |

**Para retomar o código:** o `m3a` é o branch limpo da etapa; o `continuacao/2.0` é o
retrato de tudo. Perguntar ao dono em qual dos dois a 3a continua (o mais simples é
seguir no `continuacao/2.0`).

A `release/2.0` só anda por fast-forward, com aceite explícito, na ordem 2c → 3a, e
chega à `main` por **merge commit** (nunca squash nem rebase): o
`.git-blame-ignore-revs` guarda o hash do commit da formatação (`cc0f83f`).

## 3. Como o dono quer que se trabalhe

- **A sessão pai só conduz; não escreve o código da etapa.** Rodada de perguntas →
  plano em `docs/etapas/` com "Doc consultada" → **aceite** → **uma** sessão de
  implementação (`start_session`, `user_asked`, `fresh`, `use_worktree: true`) com um
  brief que se baste → conferir diff, CI e relatório antes de dizer que acabou.
- Se algo não bate, **devolver por mensagem à mesma sessão**, não abrir outra. Ela nunca
  é limpa nem arquivada antes de o dono ler o relatório.
- **Só a sessão de implementação roda a suíte**, uma por vez na máquina. Ela roda
  `graphify update .` no fim, comita por item, e o commit de docs leva `[skip ci]`.
- **Revisão** por um `Workflow` dentro dela, depois da suíte verde: no máximo 4
  revisores e 3 verificadores por achado, que tentam refutar (o dono pode escrever um
  teto "+Nk"). Só leem; não rodam testes. Lentes em Rust: unsafe e recursos por sistema;
  panics de dados externos e compatibilidade da config; consumo parado e por quadro;
  regra de negócio. Commit de código depois da revisão recebe um revisor próprio.
- Mudança pequena: sem sessão e sem workflow; um revisor basta. Ultracode desligado.
- **Push só do que o dono autorizou, sem forçar.** Nada de merge, `main`, PR, tag,
  release ou deploy sem pedido explícito. O aceite de um plano não vale para o próximo.
- Ao terminar uma etapa: depois de conferida, limpar o contexto da sessão pai
  (`clear_session`), sem apagar pergunta pendente; sugerir o próximo passo e esperar. O
  estado vale pelo git e pelos `.md`.
- Respostas em português. Não afirmar o que não foi medido: dizer se é conferido, relato
  ou dedução.

## 4. O que já foi feito

| Etapa | O quê | Situação |
|---|---|---|
| 1 | M1 (hotfix 1.4.3) e M0 (preparação) | aceita |
| 2a | PR-20 a 28: recursos, vazamentos e consumo | aceita |
| 2b | PR-29 a 33: lints, `SAFETY`, `crash.log`, atualizador; e2e do atualizador isolado (23 de 23) | aceita |
| 2c | PR-34 a 39: rustfmt 160, divisão de `ui`, `overlay`, `lyrics_overlay` e `settings`, `DrawCtx` em 57 funções | conferida, sem aceite |
| 3a | PR-40 config v6, PR-42 fundo recortável, PR-41a mola; PR-41b só protótipo | em andamento |

Planos: `docs/etapas/`. Relatórios das sessões: `docs/etapas/relatorios/`. Por área:
`docs/historico/`. Medições: `docs/medicoes/`.

**2c [conferido]:** `cargo fmt` sobre o pai dá a árvore exata do `cc0f83f`; a divisão só
moveu linhas; 102 chamadas de `fill_rrect` e 249 de texto e ícone equivalentes às
antigas; CI verde nos três no `965fb8d`. O resto da 2c é [relato].

**3a [relato]:** 194 testes no Windows e 135 no WSL, em debug e release; CI verde nos
três no `c463fc7`; 200 configs v6 sorteadas abrem no código da 1.4.2 e da 1.4.3. A
sessão pai **ainda não conferiu o diff da 3a**.

## 5. Decisões do dono que valem

- Rustfmt `max_width = 160` com `use_small_heuristics = "Max"`.
- SHM do X11 **fora**; PulseAudio por ponteiro cru.
- `DrawCtx` em todas as funções com argumentos demais (só a assinatura COM do `mixer.rs`
  fica de fora).
- **M3 enxuto:** páginas do card e da ilha (PR-43 e 44) vão para o começo do M6; a imagem
  girada vai ao PR-64; o `Mip` já existe.
- **Movimento:** refazer com uma mola por canal, nos 8 estilos, com aprovação **por
  estilo** olhando GIFs antes de trocar o `Toggle`.
- **Campo de texto (PR-45): nos três sistemas**, com IME. É a etapa **3b**, com plano
  próprio e protótipos antes.
- Apps vistos em `sources.toml` separado, só com o dia; o código nasce no PR-53.
- Instalação nova começa em `Compact`, que age como `Full` até o PR-52.
- Um bug achado numa etapa mecânica é registrado, não corrigido nela.

## 6. O que falta, na ordem

### 6.1 Movimento por estilo (3a, PR-41b): decisão do dono

O protótipo está em `src/card_motion.rs` e no fim de `src/demo_gif.rs`, só em
`cfg(test)`. O card continua com o `Toggle`. Para gerar os GIFs (cerca de 160 MB, fora
do git) e a página:

```powershell
$env:TASKBEAT_LANG = 'pt'; $env:TASKBEAT_SHOTS_DIR = "$PWD\build\m3a-movimento"
cargo test --release proto_movimento -- --ignored --nocapture
python docs\etapas\prototipo-movimento\indice.py build\m3a-movimento
```

Abrir `build\m3a-movimento\index.html`: 24 GIFs (8 estilos × 3 velocidades; hoje à
esquerda, proposta à direita), 7 em câmera lenta, gráficos e tempos. Cada um mostra
abrir, fechar e interromper no meio. Estes comandos vêm do código e do relatório; não
foram executados de novo na passagem.

O que o dono precisa saber para decidir [relato]:
- **Duração:** dentro de 1,25 × a de hoje; o pior é abrir o Deslizar (1,21 ×). Calculada
  pela mola, não cronometrada.
- **Abrir** sai da velocidade zero; **fechar** parte rápido e amacia.
- **Interromper demora mais que hoje** quase sempre. Reabrir com metade do fechar andada:
  Suave 50 → 233 ms, Deslizar 104 → 354 ms, Estourar 68 → 343 ms. Dá para encurtar.

Perguntar por estilo: aprova, ajusta ou recusa. **Recusado só fica como hoje se ele
disser.** Depois: a troca, suíte, `graphify update .`, revisão por workflow, correções,
CI e relatório (lista "Pronto" do plano da 3a). Faltam também as capturas do Mac contra
a base e o app em execução.

Ao trocar, tirar os dois `allow(dead_code)` de `card_motion.rs` e o `cfg(test)` do
módulo. Eles e o `type ProtoStep` foram postos na passagem, só para o clippy passar com
o protótipo no git.

### 6.2 Soak de comparação e aceite da 2c

O soak de 8 h do `m2c` (29 para 30/11): o Linux passou; o Windows **reprovou só no
working set** (1,015 MB/h, limite 1), com a memória privada plana nas últimas 4 h e sem
fechamento [conferido nas amostras]. A investigação **não provou defeito**: reproduziu
um degrau (releitura da lista do Menu Iniciar a cada 30 min, igual na base) e deixou
outros sem causa. **Nada foi corrigido e o limite não mudou.** Amostras e scripts:
`docs/medicoes/soak-2c/`.

O dono pediu a **comparação com a base `1004ef8`**: preparada, **não rodou**. O critério
está em `docs/medicoes/2.0-m2.md` e não muda depois do resultado:
- working set da base acima de 0,8 MB/h com a privada das últimas 4 h abaixo de 0,1: já
  existia antes da 2c;
- abaixo de 0,5: pode ser da 2c; repetir o `m2c` antes de concluir;
- entre os dois, ou privada crescendo: inconclusivo.

**Depois de formatar, o resultado antigo e o novo são de ambientes diferentes** (Windows
recém-instalado). Para a comparação valer, rodar de novo **os dois** (`1004ef8` e
`m2c`), em noites seguidas, e dizer isso ao dono antes. Os scripts guardados têm
caminhos trocados por `USUARIO` e hashes dos binários antigos: refazer, ensaiar sem
`-Valendo`, e só rodar quando o dono disser "Já silenciei, rodar" (o player toca um
acorde por 8 h; o mudo é do Windows, não do player). O log detalhado pode ter títulos
de músicas e abas: fora do repositório.

Com o resultado: aceite da 2c, depois da 3a, e avanço da `release/2.0` por fast-forward.

### 6.3 Etapa 3b: campo de texto (PR-45)

Sem plano ainda. A pesquisa está em `docs/etapas/pesquisa-m3/campo-de-texto-pr45.md`
(2.400 a 3.600 linhas [dedução]; `libxkbcommon` no Linux; IME, área de transferência e
foco por sistema; quatro pontos que pedem protótipo). Fazer a rodada de perguntas e o
plano antes.

### 6.4 Depois

M4 (PR-50 a 53), M5 (PR-60 a 66), M6 (páginas 43 e 44 primeiro, com
`docs/etapas/pesquisa-m3/paginas-pr43-44.md`), M7 e M8. Ver
`docs/plano-implementacao-2.0.md`. Estimativa dada ao dono: 10 a 13 etapas no total.

### 6.5 Lançar a 1.4.3

Espera o pedido do dono: versão, notas nas 4 línguas, tag e PR da `hotfix/1.4.3` para a
`main`. **Exige a chave privada de assinatura** (seção 8). O `soak.yml` só pode ser
disparado depois de estar na `main`, e é o que falta para o soak do Mac. Enquanto ela
não sai, a 1.4.2 pode fechar sozinha pelo menu da bandeja.

## 7. Pendências e riscos conhecidos

- A `release/2.0` fechou sozinha uma vez na 2a, sem causa (agora há `crash.log`).
- O card aberto ignora mudança de cores.
- Shell em MTA em três lugares; barras da ilha do Mac ao pausar; `Drop` do
  `TextRenderer`; `restart` com `tray_hwnd` 0; `fd` do inotify; `media::shutdown` do Mac
  com PID reciclado.
- `search_char` das configurações descarta emoji (par substituto) [pesquisa].
- **`tools/update-e2e.ps1` só é isolado do `ca2176e` em diante.** Na `main` e na
  `hotfix/1.4.3` ele regrava a extensão do navegador: não rodar por elas. Instalador e
  desinstalador continuam sem isolamento.
- Na 1.4.2, uma config com os enums que o M5 vai criar voltaria tudo aos padrões.
- Não verificado em nenhuma etapa: Mac em execução (só CI), captura por processo ao
  vivo, PipeWire, portal, XWayland do GNOME, monitor físico.

**Cuidados aprendidos:**
- Não confiar no cabeçalho de um script sobre isolamento; ler o caminho no código.
- Script destrutivo é ensaio por padrão; o modo de verdade exige opção explícita (um
  soak começou por engano por um argumento perdido).
- Ao reabrir o Taskbeat do dono, nunca repetir `--after-update`.
- No WSL, o `ci-mpris.py` deixa um `bash` em laço se só o Python for morto.
- Uma sessão não escreve na worktree de outra.

## 8. O que não está no git

- **Chave privada de assinatura das atualizações e a senha dela.** Ficam fora do
  repositório por desenho (`tools/new-update-key.ps1`). **Sem a chave, nenhuma versão nova
  chega pelo atualizador a quem já usa o Taskbeat.** O dono guarda a cópia. Perguntar se
  foi restaurada, sem pedir a chave nem a senha no chat.
- GIFs do protótipo (regeráveis, 6.1).
- Logs do soak e despejos de falha (podem ter dados pessoais).
- `graphify-out/` (regerável).

## 9. Preparar a máquina nova

1. Git, GitHub CLI (`gh auth login`, feito pelo dono), Rust pelo rustup (o
   `rust-toolchain.toml` escolhe a 1.100.1), Visual Studio Build Tools com C++ e o SDK do
   Windows, PowerShell 7, Python 3.
2. `rustup target add aarch64-apple-darwin` (o clippy do Mac roda no Windows).
3. WSL com Ubuntu e as dependências do `.github/workflows/linux.yml`;
   `CARGO_TARGET_DIR` no ext4.
4. `git clone`, `git switch continuacao/2.0`,
   `git config blame.ignoreRevsFile .git-blame-ignore-revs`.
5. Conferir: `cargo fmt --all --check`, `cargo test --locked`,
   `cargo clippy --all-targets --locked`.
6. Opcional: o `graphify`, que o fluxo usa no fim de cada etapa.

## 10. Mapa dos documentos

| Onde | O quê |
|---|---|
| `CLAUDE.md` | regras do projeto (ler sempre) |
| `docs/plano-proximas-versoes.md` | o quê e por quê da 2.0 (12 recursos, bugs, consumo) |
| `docs/plano-implementacao-2.0.md` | os PRs por marco, M0 a M8 |
| `docs/etapas/` | plano aceito de cada etapa |
| `docs/etapas/relatorios/` | relatórios das sessões (caminhos trocados por `USUARIO`) |
| `docs/etapas/pesquisa-m3/` | consultas do M3: **podem ser refutadas pelo código** |
| `docs/etapas/prototipo-movimento/` | gerador da página dos GIFs |
| `docs/historico/` | o que foi feito, por área |
| `docs/medicoes/` | medições; `soak-2c/` tem as amostras |
