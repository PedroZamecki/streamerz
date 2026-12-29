# Core / Misc (subações)

Subações pequenas: uma nota que não faz nada ao rodar e uma linha para o registro.

## Comment

- Classe: subação
- Código: 1009
- Tipo: Comment
- Categoria: Core/Misc
- Requisitos: nada

Uma nota guardada na ação. Não faz nada quando a ação roda.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Comentário | `value` | O texto da nota. Pode ter várias linhas. |
| Cor (#RRGGBB) | `color` | Uma cor no formato #RRGGBB. As execuções não a usam. |

### Argumentos

Nenhum valor definido.

## Log

- Classe: subação
- Código: 1020
- Tipo: LogEntry
- Categoria: Core/Misc
- Requisitos: nada

Escreve uma linha no registro do Streamerz. As variáveis da mensagem são preenchidas primeiro.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Nível | `logLevel` | Verbose, Debug, Information ou Warning. É guardado, mas ainda não é usado: toda linha é escrita como Information. |
| Mensagem | `message` | O texto a registrar. Pode ter várias linhas. |

### Argumentos

Nenhum valor definido.

### Observações

- O nível é guardado, mas ainda não é usado. Toda linha é escrita como Information.
