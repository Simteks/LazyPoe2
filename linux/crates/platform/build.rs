fn main() {
    println!("cargo::rerun-if-changed=models");
    for model in ["PP-OCRv6_det_small.onnx", "PP-OCRv6_rec_small.onnx"] {
        if !std::path::Path::new("models").join(model).exists() {
            println!("cargo::error=the text recognition's models are missing: run linux/models.sh");
        }
    }
}
