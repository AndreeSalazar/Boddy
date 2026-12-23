//! CUDA MoE verification against independently implemented Rust scalar oracle.
use boddy_cuda::moe as gpu;
use boddy_transformer::moe as cpu;
use serde_json::{json, Value};
use std::path::Path;
fn shape(c: cpu::Config, tokens: usize) -> gpu::Shape {
    gpu::Shape {
        dim: c.dim,
        hidden: c.hidden,
        experts: c.experts,
        top: c.top,
        tokens,
    }
}
fn near(a: &[f32], b: &[f32]) -> f32 {
    assert_eq!(a.len(), b.len());
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0., f32::max)
}
fn parity(root: &Path, c: cpu::Config, tokens: usize) -> Result<Value, String> {
    let w = cpu::initialize(c, 9)?
        .into_iter()
        .map(|x| x / (c.dim as f32).sqrt())
        .collect::<Vec<_>>();
    let x: Vec<_> = (0..tokens * c.dim)
        .map(|i| ((i * 37 + 7) % 101) as f32 / 50. - 1.)
        .collect();
    let dy: Vec<_> = (0..x.len())
        .map(|i| (((i * 19 + 13) % 83) as f32 / 41. - 1.) / (tokens as f32))
        .collect();
    let mut y = Vec::new();
    let mut ids = Vec::new();
    let mut gates = Vec::new();
    let mut counts = vec![0; c.experts];
    for v in x.chunks_exact(c.dim) {
        let f = cpu::forward(c, &w, v)?;
        y.extend(f.output);
        gates.extend(f.gate);
        for i in f.selected {
            counts[i] += 1;
            ids.push(i);
        }
    }
    let load: Vec<_> = counts
        .iter()
        .map(|&n| n as f32 / (tokens * c.top) as f32)
        .collect();
    let mut dw = vec![0.; w.len()];
    let mut dx = Vec::new();
    for (v, grad) in x.chunks_exact(c.dim).zip(dy.chunks_exact(c.dim)) {
        let (g, d) = cpu::backward(c, &w, v, grad, &load, 0.02)?;
        dx.extend(d);
        for (a, b) in dw.iter_mut().zip(g) {
            *a += b;
        }
    }
    let out = gpu::run(
        root,
        shape(c, tokens),
        &w,
        &x,
        &dy,
        gpu::Options {
            steps: 0,
            rate: 0.,
            alpha: 0.02,
        },
    )?;
    let inactive_zero = counts.iter().enumerate().all(|(e, &n)| {
        n != 0
            || out.gradient[c.router() + e * c.bank()..c.router() + (e + 1) * c.bank()]
                .iter()
                .all(|&g| g == 0.)
    });
    let err_y = near(&out.output, &y);
    let err_dw = near(&out.gradient, &dw);
    let err_dx = near(&out.dx, &dx);
    let err_gate = near(&out.gates, &gates);
    let passed = out.ids == ids
        && out.counts == counts
        && err_y < 0.0002
        && err_dw < 0.0002
        && err_dx < 0.0002
        && err_gate < 0.00002
        && inactive_zero
        && out.weights == w;
    Ok(
        json!({"passed":passed,"parameters":w.len(),"active_per_token":c.active(),"dim":c.dim,"hidden":c.hidden,"tokens":tokens,"experts":c.experts,"top":c.top,"counts":out.counts,"ids_match":out.ids==ids,"inactive_gradients_zero":inactive_zero,"output_max_abs":err_y,"gate_max_abs":err_gate,"weight_gradient_max_abs":err_dw,"input_gradient_max_abs":err_dx,"gpu_ms":out.gpu_ms,"allocated_kib":out.allocated_kib,"sm":[out.sm.0,out.sm.1]}),
    )
}
fn data(scales: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let mut x = Vec::new();
    let mut y = Vec::new();
    for d in 0..4 {
        for &s in scales {
            let mut v = [0.; 4];
            let mut a = [0.; 4];
            v[d] = s;
            a[(d + 1) % 4] = (2. * s).tanh();
            a[(d + 2) % 4] = -s.tanh();
            x.extend(v);
            y.extend(a);
        }
    }
    (x, y)
}
fn loss(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(a, b)| (a - b).powi(2)).sum::<f32>() / (a.len() / 4) as f32 / 2.
}
fn train(root: &Path, top: usize) -> Result<Value, String> {
    let c = cpu::Config {
        dim: 4,
        hidden: 6,
        experts: 4,
        top,
    };
    let w = cpu::initialize(c, 2027)?;
    let (x, y) = data(&[0.5, 0.8, 1.1, 1.4]);
    let (hx, hy) = data(&[0.65, 0.95, 1.25]);
    let out = gpu::run(
        root,
        shape(c, x.len() / 4),
        &w,
        &x,
        &y,
        gpu::Options {
            steps: 1500,
            rate: 0.15,
            alpha: 0.02,
        },
    )?;
    let test = |w: &[f32]| {
        gpu::run(
            root,
            shape(c, hx.len() / 4),
            w,
            &hx,
            &vec![0.; hx.len()],
            gpu::Options {
                steps: 0,
                rate: 0.,
                alpha: 0.,
            },
        )
    };
    let before = test(&w)?;
    let after = test(&out.weights)?;
    let before_loss = loss(&before.output, &hy);
    let after_loss = loss(&after.output, &hy);
    Ok(
        json!({"passed":after_loss<before_loss*0.1&&after.counts.iter().all(|&n|n>0),"top":top,"experts":c.experts,"steps":1500,"train_rows":x.len()/4,"held_rows":hx.len()/4,"total":c.parameters(),"active":c.active(),"held_before":before_loss,"held_after":after_loss,"load":after.counts,"gpu_ms":out.gpu_ms,"elapsed_ms":out.elapsed_ms,"train_before":loss(&out.initial,&y),"train_after":loss(&out.output,&y)}),
    )
}
pub fn verify(root: &Path) -> Result<Value, String> {
    let cases = [
        parity(
            root,
            cpu::Config {
                dim: 4,
                hidden: 6,
                experts: 4,
                top: 2,
            },
            8,
        )?,
        parity(
            root,
            cpu::Config {
                dim: 128,
                hidden: 256,
                experts: 8,
                top: 2,
            },
            16,
        )?,
        parity(
            root,
            cpu::Config {
                dim: 1024,
                hidden: 256,
                experts: 4,
                top: 2,
            },
            4,
        )?,
        parity(
            root,
            cpu::Config {
                dim: 8,
                hidden: 8,
                experts: 8,
                top: 2,
            },
            1,
        )?,
    ];
    let sparse = train(root, 2)?;
    let dense = train(root, 4)?;
    let passed = cases.iter().all(|x| x["passed"] == true)
        && sparse["passed"] == true
        && dense["passed"] == true;
    Ok(
        json!({"passed":passed,"parity":cases,"sparse":sparse,"dense_control":dense,"scope":"single MoE FFN, synthetic regression, not a language model"}),
    )
}
/// Compare requested expert budgets on the same large resident block.
/// Zero learning rate: compute forward/backward without modifying parameters.
fn effort_bench(root: &Path) -> Result<Value, String> {
    use cpu::effort::Effort;
    let c = cpu::Config {
        dim: 512,
        hidden: 1024,
        experts: 16,
        top: 2,
    };
    let w = cpu::initialize(c, 2027)?
        .into_iter()
        .map(|x| x / (c.dim as f32).sqrt())
        .collect::<Vec<_>>();
    let tokens = 64;
    let x: Vec<_> = (0..tokens * c.dim)
        .map(|i| ((i * 37 + 7) % 101) as f32 / 50. - 1.)
        .collect();
    let target = vec![0.; x.len()];
    let mut rows = Vec::new();
    let hypothetical = cpu::Config {
        dim: 1024,
        hidden: 3584,
        experts: 8,
        top: 2,
    };
    for (label, mode) in [
        ("normal", Effort::Normal),
        ("deep", Effort::Deep),
        ("ultra", Effort::Ultra),
    ] {
        let cfg = cpu::Config {
            top: mode.top(c.experts)?,
            ..c
        };
        let budget = mode.budget(hypothetical, 2131, 96, 24)?;
        let out = gpu::run(
            root,
            shape(cfg, tokens),
            &w,
            &x,
            &target,
            gpu::Options {
                steps: 32,
                rate: 0.,
                alpha: 0.,
            },
        )?;
        rows.push(json!({"mode":label,"top":cfg.top,"block_parameters":cfg.parameters(),"block_active_per_token":cfg.active(),"tokens":tokens,"forward_backward_iterations":33,"gpu_ms":out.gpu_ms,"allocated_kib":out.allocated_kib,"counts":out.counts,"exact_weights_unchanged":out.weights==w,"decoder_hypothetical_total":budget.total,"decoder_hypothetical_active":budget.active_per_token_upper_bound}));
    }
    Ok(
        json!({"passed":rows.iter().all(|r|r["exact_weights_unchanged"]==true),"modes":rows,"scope":"fixed compute budgets, zero learning rate, resident FFN; not learned effort or language quality"}),
    )
}
pub fn effort(root: &Path) -> Result<Value, String> {
    effort_bench(root)
}
