# Amostras do soak da etapa 2c

Dados brutos do que está em `docs/medicoes/2.0-m2.md`. Os caminhos da máquina foram
trocados por `USUARIO`; os logs do app não vieram (podem ter títulos de músicas e abas).

- `windows/` e `linux/`: CSV e resumo do soak de 8 h do `965fb8d`, de 29 para 30/11/2026.
- `investigacao/`: composição do working set por DLL (r1 a r5) e as sondas. O `patch.py`
  altera uma **cópia** do código; nada disso entra no app.
- `scripts/`: o soak da base `1004ef8`, preparado e **não executado**, e o invólucro usado
  no do `m2c` (`*-m2c`). São referência, não ferramenta pronta: têm caminhos e hashes da
  máquina antiga e **fecham e reabrem o Taskbeat instalado**. Ler inteiros, refazer e
  ensaiar sem `-Valendo` antes de usar.
