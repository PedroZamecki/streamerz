# Core / File Tail (subações)

Subações para os observadores de cauda, que acompanham as linhas novas de um arquivo e são o assunto do gatilho File Tail Changed.

## Set File Tail State

- Classe: subação
- Código: 1030
- Tipo: SetFileTailState
- Categoria: Core/File Tail
- Requisitos: nada

Ativa, desativa ou alterna um observador de cauda (página Arquivos), pelo ID. A mudança é salva e ele começa ou para na hora.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| ID do File Tail | `fileTailId` | O ID do observador de cauda. |
| Estado | `state` | Ativar (0), Desativar (1) ou Alternar (2). |

### Argumentos

Nenhum valor definido.

### Observações

- Um ID que não corresponde a nenhum observador de cauda não faz nada.
