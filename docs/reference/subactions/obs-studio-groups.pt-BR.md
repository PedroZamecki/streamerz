# OBS Studio / Groups (subações)

Subações que trabalham com grupos do OBS: um grupo é um conjunto de fontes que o OBS trata como um único item.

## Set Random Group Source Visible

- Classe: subação
- Código: 31
- Tipo: ObsRandomGroupSourceVisible
- Categoria: OBS Studio/Groups
- Requisitos: uma conexão com o OBS (a escolhida, senão a primeira conectada)

Mostra uma fonte de um grupo, sorteada, e esconde as outras do grupo.

### Campos

| Campo | Chave | Conteúdo |
| --- | --- | --- |
| Conexão | `connectionId` | A conexão com o OBS, por ID ou nome. Vazio usa a primeira conectada. |
| Cena | `sceneName` | Guardado na ação, mas não é lido. |
| Grupo | `groupName` | O nome do grupo. As variáveis são preenchidas primeiro. |

### Argumentos

Nenhum valor definido.

### Observações

- Se o grupo está vazio ou o OBS não responde, nada muda.
- O campo Cena não é usado. O nome do grupo é o que se procura no OBS.
