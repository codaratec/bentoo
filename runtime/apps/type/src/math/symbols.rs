// SPDX-License-Identifier: MIT
// Frozen symbol data from type math/symbols-compat.ts. Kept as Rust source so
// per-app source fingerprints include every table used by the binary.
pub(super) const JSON: &str = r###"{
  "ACCENTS": {
    "hat": "ˆ",
    "widehat": "ˆ",
    "check": "ˇ",
    "tilde": "˜",
    "widetilde": "˜",
    "acute": "´",
    "grave": "`",
    "dot": "˙",
    "ddot": "¨",
    "breve": "˘",
    "bar": "ˉ",
    "vec": "⇀",
    "mathring": "˚"
  },
  "ALPHABETS": {
    "mathbb": {
      "A": "𝔸",
      "B": "𝔹",
      "C": "ℂ",
      "D": "𝔻",
      "E": "𝔼",
      "F": "𝔽",
      "G": "𝔾",
      "H": "ℍ",
      "I": "𝕀",
      "J": "𝕁",
      "K": "𝕂",
      "L": "𝕃",
      "M": "𝕄",
      "N": "ℕ",
      "O": "𝕆",
      "P": "ℙ",
      "Q": "ℚ",
      "R": "ℝ",
      "S": "𝕊",
      "T": "𝕋",
      "U": "𝕌",
      "V": "𝕍",
      "W": "𝕎",
      "X": "𝕏",
      "Y": "𝕐",
      "Z": "ℤ"
    },
    "mathcal": {
      "A": "𝒜",
      "B": "ℬ",
      "C": "𝒞",
      "D": "𝒟",
      "E": "ℰ",
      "F": "ℱ",
      "G": "𝒢",
      "H": "ℋ",
      "I": "ℐ",
      "J": "𝒥",
      "K": "𝒦",
      "L": "ℒ",
      "M": "ℳ",
      "N": "𝒩",
      "O": "𝒪",
      "P": "𝒫",
      "Q": "𝒬",
      "R": "ℛ",
      "S": "𝒮",
      "T": "𝒯",
      "U": "𝒰",
      "V": "𝒱",
      "W": "𝒲",
      "X": "𝒳",
      "Y": "𝒴",
      "Z": "𝒵"
    },
    "mathfrak": {
      "A": "𝔄",
      "B": "𝔅",
      "C": "ℭ",
      "D": "𝔇",
      "E": "𝔈",
      "F": "𝔉",
      "G": "𝔊",
      "H": "ℌ",
      "I": "ℑ",
      "J": "𝔍",
      "K": "𝔎",
      "L": "𝔏",
      "M": "𝔐",
      "N": "𝔑",
      "O": "𝔒",
      "P": "𝔓",
      "Q": "𝔔",
      "R": "ℜ",
      "S": "𝔖",
      "T": "𝔗",
      "U": "𝔘",
      "V": "𝔙",
      "W": "𝔚",
      "X": "𝔛",
      "Y": "𝔜",
      "Z": "ℨ"
    }
  },
  "BIG_OPS": {
    "sum": "∑",
    "prod": "∏",
    "coprod": "∐",
    "bigcup": "⋃",
    "bigcap": "⋂",
    "bigvee": "⋁",
    "bigwedge": "⋀",
    "bigoplus": "⨁",
    "bigotimes": "⨂",
    "bigodot": "⨀",
    "bigsqcup": "⨆",
    "biguplus": "⨄"
  },
  "CHAR_CLASS": {
    "+": {
      "ch": "+",
      "cls": "bin"
    },
    "-": {
      "ch": "−",
      "cls": "bin"
    },
    "*": {
      "ch": "∗",
      "cls": "bin"
    },
    "/": {
      "ch": "/",
      "cls": "ord"
    },
    "=": {
      "ch": "=",
      "cls": "rel"
    },
    "<": {
      "ch": "<",
      "cls": "rel"
    },
    ">": {
      "ch": ">",
      "cls": "rel"
    },
    ",": {
      "ch": ",",
      "cls": "punct"
    },
    ";": {
      "ch": ";",
      "cls": "punct"
    },
    ":": {
      "ch": ":",
      "cls": "rel"
    },
    "(": {
      "ch": "(",
      "cls": "open"
    },
    "[": {
      "ch": "[",
      "cls": "open"
    },
    ")": {
      "ch": ")",
      "cls": "close"
    },
    "]": {
      "ch": "]",
      "cls": "close"
    },
    "|": {
      "ch": "|",
      "cls": "ord"
    },
    "!": {
      "ch": "!",
      "cls": "close"
    },
    "?": {
      "ch": "?",
      "cls": "ord"
    },
    ".": {
      "ch": ".",
      "cls": "ord"
    },
    "\"": {
      "ch": "”",
      "cls": "ord"
    }
  },
  "DELIMS": {
    "(": "(",
    ")": ")",
    "[": "[",
    "]": "]",
    "|": "|",
    "/": "/",
    ".": "",
    "\\{": "{",
    "\\}": "}",
    "\\|": "‖",
    "\\langle": "⟨",
    "\\rangle": "⟩",
    "\\lceil": "⌈",
    "\\rceil": "⌉",
    "\\lfloor": "⌊",
    "\\rfloor": "⌋",
    "\\lbrace": "{",
    "\\rbrace": "}",
    "\\vert": "|",
    "\\Vert": "‖",
    "\\uparrow": "↑",
    "\\downarrow": "↓"
  },
  "ESCAPED": {
    "{": {
      "ch": "{",
      "cls": "open"
    },
    "}": {
      "ch": "}",
      "cls": "close"
    },
    "%": {
      "ch": "%",
      "cls": "ord"
    },
    "$": {
      "ch": "$",
      "cls": "ord"
    },
    "&": {
      "ch": "&",
      "cls": "ord"
    },
    "#": {
      "ch": "#",
      "cls": "ord"
    },
    "_": {
      "ch": "_",
      "cls": "ord"
    },
    "|": {
      "ch": "‖",
      "cls": "ord"
    }
  },
  "GREEK_LOWER": {
    "alpha": "α",
    "beta": "β",
    "gamma": "γ",
    "delta": "δ",
    "epsilon": "ϵ",
    "varepsilon": "ε",
    "zeta": "ζ",
    "eta": "η",
    "theta": "θ",
    "vartheta": "ϑ",
    "iota": "ι",
    "kappa": "κ",
    "lambda": "λ",
    "mu": "μ",
    "nu": "ν",
    "xi": "ξ",
    "omicron": "ο",
    "pi": "π",
    "varpi": "ϖ",
    "rho": "ρ",
    "varrho": "ϱ",
    "sigma": "σ",
    "varsigma": "ς",
    "tau": "τ",
    "upsilon": "υ",
    "phi": "ϕ",
    "varphi": "φ",
    "chi": "χ",
    "psi": "ψ",
    "omega": "ω"
  },
  "GREEK_UPPER": {
    "Gamma": "Γ",
    "Delta": "Δ",
    "Theta": "Θ",
    "Lambda": "Λ",
    "Xi": "Ξ",
    "Pi": "Π",
    "Sigma": "Σ",
    "Upsilon": "Υ",
    "Phi": "Φ",
    "Psi": "Ψ",
    "Omega": "Ω"
  },
  "INT_OPS": {
    "int": "∫",
    "iint": "∬",
    "iiint": "∭",
    "oint": "∮",
    "oiint": "∯"
  },
  "NAMED_OPS": {
    "sin": false,
    "cos": false,
    "tan": false,
    "cot": false,
    "sec": false,
    "csc": false,
    "arcsin": false,
    "arccos": false,
    "arctan": false,
    "sinh": false,
    "cosh": false,
    "tanh": false,
    "coth": false,
    "log": false,
    "ln": false,
    "lg": false,
    "exp": false,
    "det": false,
    "dim": false,
    "deg": false,
    "arg": false,
    "ker": false,
    "hom": false,
    "Pr": false,
    "gcd": true,
    "lim": true,
    "limsup": true,
    "liminf": true,
    "max": true,
    "min": true,
    "sup": true,
    "inf": true
  },
  "SPACES": {
    ",": 0.16666666666666666,
    ":": 0.2222222222222222,
    ";": 0.2777777777777778,
    "!": -0.16666666666666666,
    " ": 0.3333333333333333,
    "quad": 1,
    "qquad": 2,
    "enspace": 0.5,
    "thinspace": 0.16666666666666666
  },
  "SYMBOLS": {
    "times": {
      "ch": "×",
      "cls": "bin"
    },
    "div": {
      "ch": "÷",
      "cls": "bin"
    },
    "pm": {
      "ch": "±",
      "cls": "bin"
    },
    "mp": {
      "ch": "∓",
      "cls": "bin"
    },
    "cdot": {
      "ch": "⋅",
      "cls": "bin"
    },
    "ast": {
      "ch": "∗",
      "cls": "bin"
    },
    "star": {
      "ch": "⋆",
      "cls": "bin"
    },
    "circ": {
      "ch": "∘",
      "cls": "bin"
    },
    "bullet": {
      "ch": "∙",
      "cls": "bin"
    },
    "oplus": {
      "ch": "⊕",
      "cls": "bin"
    },
    "ominus": {
      "ch": "⊖",
      "cls": "bin"
    },
    "otimes": {
      "ch": "⊗",
      "cls": "bin"
    },
    "oslash": {
      "ch": "⊘",
      "cls": "bin"
    },
    "odot": {
      "ch": "⊙",
      "cls": "bin"
    },
    "cup": {
      "ch": "∪",
      "cls": "bin"
    },
    "cap": {
      "ch": "∩",
      "cls": "bin"
    },
    "setminus": {
      "ch": "∖",
      "cls": "bin"
    },
    "wedge": {
      "ch": "∧",
      "cls": "bin"
    },
    "vee": {
      "ch": "∨",
      "cls": "bin"
    },
    "land": {
      "ch": "∧",
      "cls": "bin"
    },
    "lor": {
      "ch": "∨",
      "cls": "bin"
    },
    "sqcup": {
      "ch": "⊔",
      "cls": "bin"
    },
    "sqcap": {
      "ch": "⊓",
      "cls": "bin"
    },
    "uplus": {
      "ch": "⊎",
      "cls": "bin"
    },
    "triangleleft": {
      "ch": "◃",
      "cls": "bin"
    },
    "triangleright": {
      "ch": "▹",
      "cls": "bin"
    },
    "le": {
      "ch": "≤",
      "cls": "rel"
    },
    "leq": {
      "ch": "≤",
      "cls": "rel"
    },
    "ge": {
      "ch": "≥",
      "cls": "rel"
    },
    "geq": {
      "ch": "≥",
      "cls": "rel"
    },
    "ne": {
      "ch": "≠",
      "cls": "rel"
    },
    "neq": {
      "ch": "≠",
      "cls": "rel"
    },
    "equiv": {
      "ch": "≡",
      "cls": "rel"
    },
    "approx": {
      "ch": "≈",
      "cls": "rel"
    },
    "cong": {
      "ch": "≅",
      "cls": "rel"
    },
    "sim": {
      "ch": "∼",
      "cls": "rel"
    },
    "simeq": {
      "ch": "≃",
      "cls": "rel"
    },
    "propto": {
      "ch": "∝",
      "cls": "rel"
    },
    "ll": {
      "ch": "≪",
      "cls": "rel"
    },
    "gg": {
      "ch": "≫",
      "cls": "rel"
    },
    "subset": {
      "ch": "⊂",
      "cls": "rel"
    },
    "subseteq": {
      "ch": "⊆",
      "cls": "rel"
    },
    "supset": {
      "ch": "⊃",
      "cls": "rel"
    },
    "supseteq": {
      "ch": "⊇",
      "cls": "rel"
    },
    "sqsubseteq": {
      "ch": "⊑",
      "cls": "rel"
    },
    "sqsupseteq": {
      "ch": "⊒",
      "cls": "rel"
    },
    "in": {
      "ch": "∈",
      "cls": "rel"
    },
    "notin": {
      "ch": "∉",
      "cls": "rel"
    },
    "ni": {
      "ch": "∋",
      "cls": "rel"
    },
    "mid": {
      "ch": "∣",
      "cls": "rel"
    },
    "nmid": {
      "ch": "∤",
      "cls": "rel"
    },
    "perp": {
      "ch": "⊥",
      "cls": "rel"
    },
    "parallel": {
      "ch": "∥",
      "cls": "rel"
    },
    "asymp": {
      "ch": "≍",
      "cls": "rel"
    },
    "doteq": {
      "ch": "≐",
      "cls": "rel"
    },
    "models": {
      "ch": "⊨",
      "cls": "rel"
    },
    "vdash": {
      "ch": "⊢",
      "cls": "rel"
    },
    "dashv": {
      "ch": "⊣",
      "cls": "rel"
    },
    "prec": {
      "ch": "≺",
      "cls": "rel"
    },
    "succ": {
      "ch": "≻",
      "cls": "rel"
    },
    "preceq": {
      "ch": "⪯",
      "cls": "rel"
    },
    "succeq": {
      "ch": "⪰",
      "cls": "rel"
    },
    "to": {
      "ch": "→",
      "cls": "rel"
    },
    "rightarrow": {
      "ch": "→",
      "cls": "rel"
    },
    "leftarrow": {
      "ch": "←",
      "cls": "rel"
    },
    "gets": {
      "ch": "←",
      "cls": "rel"
    },
    "leftrightarrow": {
      "ch": "↔",
      "cls": "rel"
    },
    "Rightarrow": {
      "ch": "⇒",
      "cls": "rel"
    },
    "Leftarrow": {
      "ch": "⇐",
      "cls": "rel"
    },
    "Leftrightarrow": {
      "ch": "⇔",
      "cls": "rel"
    },
    "implies": {
      "ch": "⟹",
      "cls": "rel"
    },
    "impliedby": {
      "ch": "⟸",
      "cls": "rel"
    },
    "iff": {
      "ch": "⟺",
      "cls": "rel"
    },
    "mapsto": {
      "ch": "↦",
      "cls": "rel"
    },
    "hookrightarrow": {
      "ch": "↪",
      "cls": "rel"
    },
    "uparrow": {
      "ch": "↑",
      "cls": "rel"
    },
    "downarrow": {
      "ch": "↓",
      "cls": "rel"
    },
    "nearrow": {
      "ch": "↗",
      "cls": "rel"
    },
    "searrow": {
      "ch": "↘",
      "cls": "rel"
    },
    "infty": {
      "ch": "∞",
      "cls": "ord"
    },
    "partial": {
      "ch": "∂",
      "cls": "ord"
    },
    "nabla": {
      "ch": "∇",
      "cls": "ord"
    },
    "forall": {
      "ch": "∀",
      "cls": "ord"
    },
    "exists": {
      "ch": "∃",
      "cls": "ord"
    },
    "nexists": {
      "ch": "∄",
      "cls": "ord"
    },
    "neg": {
      "ch": "¬",
      "cls": "ord"
    },
    "lnot": {
      "ch": "¬",
      "cls": "ord"
    },
    "emptyset": {
      "ch": "∅",
      "cls": "ord"
    },
    "varnothing": {
      "ch": "∅",
      "cls": "ord"
    },
    "aleph": {
      "ch": "ℵ",
      "cls": "ord"
    },
    "hbar": {
      "ch": "ℏ",
      "cls": "ord"
    },
    "ell": {
      "ch": "ℓ",
      "cls": "ord"
    },
    "imath": {
      "ch": "ı",
      "cls": "ord"
    },
    "jmath": {
      "ch": "ȷ",
      "cls": "ord"
    },
    "Re": {
      "ch": "ℜ",
      "cls": "ord"
    },
    "Im": {
      "ch": "ℑ",
      "cls": "ord"
    },
    "wp": {
      "ch": "℘",
      "cls": "ord"
    },
    "prime": {
      "ch": "′",
      "cls": "ord"
    },
    "degree": {
      "ch": "°",
      "cls": "ord"
    },
    "angle": {
      "ch": "∠",
      "cls": "ord"
    },
    "triangle": {
      "ch": "△",
      "cls": "ord"
    },
    "square": {
      "ch": "□",
      "cls": "ord"
    },
    "surd": {
      "ch": "√",
      "cls": "ord"
    },
    "top": {
      "ch": "⊤",
      "cls": "ord"
    },
    "bot": {
      "ch": "⊥",
      "cls": "ord"
    },
    "flat": {
      "ch": "♭",
      "cls": "ord"
    },
    "sharp": {
      "ch": "♯",
      "cls": "ord"
    },
    "natural": {
      "ch": "♮",
      "cls": "ord"
    },
    "clubsuit": {
      "ch": "♣",
      "cls": "ord"
    },
    "diamondsuit": {
      "ch": "♢",
      "cls": "ord"
    },
    "heartsuit": {
      "ch": "♡",
      "cls": "ord"
    },
    "spadesuit": {
      "ch": "♠",
      "cls": "ord"
    },
    "checkmark": {
      "ch": "✓",
      "cls": "ord"
    },
    "dagger": {
      "ch": "†",
      "cls": "ord"
    },
    "ddagger": {
      "ch": "‡",
      "cls": "ord"
    },
    "ldots": {
      "ch": "…",
      "cls": "ord"
    },
    "dots": {
      "ch": "…",
      "cls": "ord"
    },
    "cdots": {
      "ch": "⋯",
      "cls": "ord"
    },
    "vdots": {
      "ch": "⋮",
      "cls": "ord"
    },
    "ddots": {
      "ch": "⋱",
      "cls": "ord"
    },
    "therefore": {
      "ch": "∴",
      "cls": "ord"
    },
    "because": {
      "ch": "∵",
      "cls": "ord"
    },
    "colon": {
      "ch": ":",
      "cls": "punct"
    },
    "langle": {
      "ch": "⟨",
      "cls": "open"
    },
    "rangle": {
      "ch": "⟩",
      "cls": "close"
    },
    "lceil": {
      "ch": "⌈",
      "cls": "open"
    },
    "rceil": {
      "ch": "⌉",
      "cls": "close"
    },
    "lfloor": {
      "ch": "⌊",
      "cls": "open"
    },
    "rfloor": {
      "ch": "⌋",
      "cls": "close"
    },
    "lbrace": {
      "ch": "{",
      "cls": "open"
    },
    "rbrace": {
      "ch": "}",
      "cls": "close"
    },
    "lbrack": {
      "ch": "[",
      "cls": "open"
    },
    "rbrack": {
      "ch": "]",
      "cls": "close"
    },
    "vert": {
      "ch": "|",
      "cls": "ord"
    },
    "Vert": {
      "ch": "‖",
      "cls": "ord"
    }
  }
}
"###;
