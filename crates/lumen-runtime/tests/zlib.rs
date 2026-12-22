use lumen_runtime::{Completion, Runtime};

#[test]
fn sync_results_survive_reuse_errors_and_nested_calls() {
    let mut rt = Runtime::new();
    let source = r#"
        const z = require("node:zlib");
        const first = z.deflateSync("first");
        const saved = z.inflateSync(first);
        let failed = false;
        try { z.inflateRawSync(Buffer.from([7])); } catch (_) { failed = true; }
        if (!failed) throw new Error("reserved block accepted");

        for (const [encode, decode, offset] of [
            ["deflateSync", "inflateSync", 4],
            ["gzipSync", "gunzipSync", 8],
            ["gzipSync", "gunzipSync", 4],
        ]) {
            const data = z[encode]("validate");
            data[data.length - offset] ^= 1;
            let rejected = false;
            try { z[decode](data); } catch (_) { rejected = true; }
            if (!rejected) throw new Error(decode + " accepted a corrupt trailer");
            data[data.length - offset] ^= 1;
            if (z[decode](data).toString() !== "validate") throw new Error("recovery failed");
        }

        // Conversion can run user code, including another compression call.
        let nested;
        const outer = z.deflateSync({
            length: 1,
            get 0() {
                nested = z.gzipSync("nested");
                return 65;
            }
        });
        if (z.inflateSync(outer).toString() !== "A" || z.gunzipSync(nested).toString() !== "nested")
            throw new Error("nested output corrupted");
        const view = new Uint8Array([0, 65, 66, 0]).subarray(1, 3);
        const result = z.inflateSync(z.deflateSync(view));
        if (!Buffer.isBuffer(result) || result.toString() !== "AB")
            throw new Error("incorrect Buffer or view bounds");
        view[0] = 67;
        if (z.inflateSync(z.deflateSync(view)).toString() !== "CB" || result.toString() !== "AB")
            throw new Error("stale input or aliased output");
        const large = "a".repeat(300000);
        if (z.inflateRawSync(z.deflateRawSync(large)).toString() !== large)
            throw new Error("large round trip failed");
        if (saved.toString() !== "first" || z.inflateSync(first).toString() !== "first")
            throw new Error("earlier result changed");
    "#;
    if let Completion::Throw { name, message } = rt.eval(source).unwrap() {
        panic!("{name}: {message}");
    }
}

#[test]
fn raw_and_zlib_honor_preset_dictionary() {
    let mut rt = Runtime::new();
    let source = r#"
        const z = require("node:zlib");
        const dictionary = Buffer.from("hello world hello world");
        const data = Buffer.from("hello world");
        const raw = z.deflateRawSync(data, { dictionary });
        const plain = z.deflateRawSync(data);
        if (raw.equals(plain))
            throw new Error("deflateRawSync ignored the preset dictionary");
        if (z.inflateRawSync(raw, { dictionary }).toString() !== "hello world")
            throw new Error("inflateRawSync did not use the preset dictionary");
        // Node 26 encodes this payload with the dictionary as 43620200.
        if (
            z.inflateRawSync(Buffer.from("43620200", "hex"), { dictionary }).toString() !==
            "hello world"
        )
            throw new Error("inflateRawSync rejected a Node dictionary stream");
        let missing = false;
        try { z.inflateRawSync(raw); } catch (_) { missing = true; }
        if (!missing)
            throw new Error("inflateRawSync accepted a dictionary stream without the dictionary");

        const wrapped = z.deflateSync(data, { dictionary });
        if (z.inflateSync(wrapped, { dictionary }).toString() !== "hello world")
            throw new Error("inflateSync did not use the preset dictionary");
        let missingWrapped = false;
        try { z.inflateSync(wrapped); } catch (_) { missingWrapped = true; }
        if (!missingWrapped)
            throw new Error("inflateSync accepted a dictionary stream without the dictionary");
    "#;
    if let Completion::Throw { name, message } = rt.eval(source).unwrap() {
        panic!("{name}: {message}");
    }
}
