import math
import random
from ..data import row

def exercise(family, i):
    rng = random.Random(2199 + i * 97 + family * 10000)
    n = i + 23
    v = [n, *[rng.randint(-38, 38) for _ in range(5)]]
    v2 = [n + 3, *[rng.randint(-12, 12) for _ in range(5)]]
    a, b = n * 6, n * 4 + rng.randint(1, 13)
    word = "r" + chr(97+i%26) + str(n) + "a" * (i%5+1)
    x = str(v)
    y = str(v2)
    # Each tuple: bilingual instruction, reference Rust, Python, independently computed output.
    cases = [
      ("suma solo los elementos pares de", "sum only even elements of", x,
       f"let v = {x};\n    println!(\"{{}}\", v.iter().filter(|&&n| n % 2 == 0).sum::<i32>());",
       f"v = {x}\nprint(sum(n for n in v if n % 2 == 0))", sum(z for z in v if z%2==0)),
      ("cuenta los elementos negativos de", "count negative elements of", x,
       f"let v = {x};\n    println!(\"{{}}\", v.iter().filter(|&&n| n < 0).count());",
       f"v = {x}\nprint(sum(n < 0 for n in v))", sum(z<0 for z in v)),
      ("calcula la suma de diferencias absolutas consecutivas de", "sum consecutive absolute differences of", x,
       f"let v: [i32; 6] = {x};\n    println!(\"{{}}\", v.windows(2).map(|p| (p[1] - p[0]).abs()).sum::<i32>());",
       f"v = {x}\nprint(sum(abs(b-a) for a,b in zip(v,v[1:])))", sum(abs(v[j+1]-v[j]) for j in range(5))),
      ("calcula la suma de cuadrados de", "sum squares of", x,
       f"let v = {x};\n    println!(\"{{}}\", v.iter().map(|n| n * n).sum::<i32>());",
       f"v = {x}\nprint(sum(n*n for n in v))", sum(z*z for z in v)),
      ("calcula el producto escalar de", "compute the dot product of", x+" y "+y,
       f"let a = {x};\n    let b = {y};\n    println!(\"{{}}\", a.iter().zip(b.iter()).map(|(x,y)| x*y).sum::<i32>());",
       f"a = {x}\nb = {y}\nprint(sum(x*y for x,y in zip(a,b)))", sum(z*q for z,q in zip(v,v2))),
      ("calcula el máximo común divisor de", "compute the greatest common divisor of", f"{a}, {b}",
       f"let (mut a, mut b) = ({a}, {b});\n    while b != 0 {{ let r = a % b; a = b; b = r; }}\n    println!(\"{{a}}\");",
       f"a,b = {a},{b}\nwhile b:\n    a,b = b,a%b\nprint(a)", math.gcd(a,b)),
      ("invierte los caracteres de la cadena", "reverse the characters of the string", repr(word),
       f"let s = \"{word}\";\n    println!(\"{{}}\", s.chars().rev().collect::<String>());",
       f"s = {word!r}\nprint(s[::-1])", word[::-1]),
      ("cuenta apariciones de a en la cadena", "count occurrences of a in the string", repr(word),
       f"let s = \"{word}\";\n    println!(\"{{}}\", s.chars().filter(|&c| c == 'a').count());",
       f"s = {word!r}\nprint(s.count('a'))", word.count("a")),
      ("calcula la diferencia entre máximo y mínimo de", "compute maximum minus minimum of", x,
       f"let v = {x};\n    println!(\"{{}}\", v.iter().max().unwrap() - v.iter().min().unwrap());",
       f"v = {x}\nprint(max(v)-min(v))", max(v)-min(v)),
      ("cuenta valores distintos en", "count distinct values in", x,
       f"let v = {x};\n    let unique: std::collections::BTreeSet<_> = v.iter().collect();\n    println!(\"{{}}\", unique.len());",
       f"v = {x}\nprint(len(set(v)))", len(set(v))),
      ("calcula la suma de los múltiplos de tres entre 1 y", "sum multiples of three from 1 through", str(n),
       f"println!(\"{{}}\", (1..={n}).filter(|n| n % 3 == 0).sum::<i32>());",
       f"print(sum(k for k in range(1,{n+1}) if k%3==0))", sum(range(3,n+1,3))),
      ("calcula la suma de los primeros cinco valores de", "sum the first five values of", x,
       f"let v = {x};\n    println!(\"{{}}\", v.iter().take(5).sum::<i32>());",
       f"v = {x}\nprint(sum(v[:5]))", sum(v[:5])),
    ]
    es,en,inp,rs,py,out = cases[family]
    return es,en,inp,"fn main() {\n    "+rs+"\n}\n",py+"\n",str(out)+"\n"

def code_rows():
    for family in range(12):
        for i in range(40):
            es,en,inp,rs,py,out = exercise(family,i)
            split = "held" if i >= 32 else "train"
            group = f"code-{family:02}-{i:02}"
            for lang, code in [("rust",rs),("python",py)]:
                # Paired languages and paraphrases share the SAME split.
                prompts = [f"En {lang}, {es} {inp}. Imprime el resultado."]
                if split == "train":
                    prompts += [f"Using {lang}, {en} {inp.replace(' y ',' and ')}. Print the result."]
                else:
                    prompts = [f"Show a {lang} program to {en} {inp.replace(' y ',' and ')}; output the result."]
                for q in prompts:
                    yield split,row("code_"+lang,q,code,group,"original:python-lab-v1",stdout=out)

