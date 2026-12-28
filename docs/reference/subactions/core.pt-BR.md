# Core (subações)

Subações básicas que moldam o andamento de uma ação, como esperar antes da próxima etapa.

## Delay

- Classe: subação
- Código: 1002
- Tipo: DelayAction
- Categoria: Core
- Requisitos: nada

Espera antes de a próxima subação rodar. A espera é em milissegundos. Com Aleatório ligado, a espera é sorteada entre o atraso e o valor de "Até", quando esse valor é maior.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Atraso (ms) | `value` | Quanto tempo esperar, em milissegundos. |
| Aleatório | `random` | Ligado: sorteia uma espera entre `value` e `maxValue`. |
| Até (ms) | `maxValue` | A espera mais longa. Só é usada quando Aleatório está ligado e ela é maior que `value`. |

### Argumentos

Nenhum valor definido.

### Observações

- A espera segura o resto da ação, então as subações seguintes esperam também.
