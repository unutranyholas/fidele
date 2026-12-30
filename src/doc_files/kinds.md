```mermaid
flowchart TD
  a["Start here"] -->|"goes with a label"| b{"Is it fine?"}
  b -->|yes| c(("Done"))
  b -.->|"no, again"| a
  subgraph group["A group"]
    d[(Store)] ==>|thick label| e>Flag]
  end
  c --> d
```

```mermaid
stateDiagram-v2
  [*] --> Closed
  Closed --> Open: Enter, F2, typed key, double click, api startEditing
  Open --> Closed: Escape (cancel)
  Open --> Open: Tab (commit, open the next editable cell)
  state Open {
    [*] --> Holding
    Holding --> AwaitsCommit: reopened on the cell it commits
    AwaitsCommit --> Holding: editCommitted brings the written value
  }
  note right of Closed: Nothing is open
  click Open "code:a.ts"
```

```mermaid
sequenceDiagram
  participant V as View
  participant S as step()
  V->>S: Input with a long enough label
  activate S
  S-->>V: Effects
  deactivate S
  Note over V,S: They go round
  loop Every key
    V->>V: Look at itself
  end
  alt open
    S->>V: commit
  else closed
    S->>V: nothing
  end
```

```mermaid
classDiagram
  class Grid {
    +state GridState
    -size int
    +step(input) Step
  }
  Grid "1" --> "many" Row : has rows
  Row <|-- TreeRow : is a
  click Grid "code:a.ts"
```

```mermaid
erDiagram
  CUSTOMER ||--o{ ORDER : places
  ORDER ||--|{ LINE : contains
  CUSTOMER {
    string name PK
    int age "in years"
  }
```

```mermaid
gantt
  title A plan
  dateFormat YYYY-MM-DD
  section One
  First task :a1, 2026-01-01, 10d
  Second, longer named task :after a1, 5d
  section Two
  Third :crit, 2026-01-08, 6d
```

```mermaid
pie title Lines
  "core" : 2976
  "react" : 4317
  "compat" : 122
```

```mermaid
mindmap
  root((Grid))
    Core
      Focus
      Ranges
    View
      Effects
```

```mermaid
timeline
  title History
  2025 : Web page : Comments
  2026 : Rust : No Node
```

```mermaid
gitGraph
  commit id: "start"
  branch feature
  commit id: "work"
  checkout main
  commit id: "other"
  merge feature tag: "v1"
```

```mermaid
journey
  title A day
  section Morning
    Read code: 5: Me
    Fix bug: 2: Me, Agent
```

```mermaid
quadrantChart
  title Reach
  x-axis Low --> High
  y-axis Cheap --> Dear
  quadrant-1 Think
  quadrant-2 Avoid
  quadrant-3 Later
  quadrant-4 Do
  A: [0.3, 0.6]
  B: [0.7, 0.2]
```

```mermaid
xychart-beta
  title "Lines"
  x-axis [jan, feb, mar]
  y-axis "Count" 0 --> 100
  bar [30, 60, 90]
  line [20, 50, 95]
```

```mermaid
sankey-beta

A,B,10
A,C,5
B,D,7
```

```mermaid
block-beta
  columns 3
  a["One"] b["Two"] c["Three"]
  d["Wide"]:3
  a --> d
```

```mermaid
kanban
  todo[To do]
    t1[Write tests]
  done[Done]
    t2[Port]
```

```mermaid
C4Context
  title System
  Person(u, "Reader", "Reads code")
  System(f, "Fidele", "Shows it")
  Rel(u, f, "Uses", "Mac")
```
