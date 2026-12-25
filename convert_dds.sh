#!/usr/bin/env bash

# 并行线程数（根据你的 CPU 核心数调整，8 或 16 都可以）
JOBS=8

convert_file() {
    local dds_file="$1"
    # 在原文件同目录下生成同名 .ktx2（如果你想输出到单独文件夹，可告诉我修改路径规则）
    local out_file="${dds_file%.*}.ktx2"

    # 如果已经转换过且非空，自动跳过（支持断点续传）
    if [[ -s "$out_file" ]]; then
        return 0
    fi

    # 匹配路径中的 model_ns 或文件名中的 _ns.dds / normal / _n_
    if [[ "$dds_file" == *"/model_ns/"* || "$dds_file" == *"_ns.dds" || "$dds_file" =~ ([Nn]ormal|_n_) ]]; then
        # 【法线+高光贴图】：必须使用线性空间 (UNORM) + 高画质 UASTC，保留 Alpha 通道高光数据
        magick "$dds_file" png:- | ktx create --format R8G8B8A8_UNORM --encode uastc --zstd 18 --generate-mipmap - "$out_file"
    else
        # 【漫反射颜色贴图 (_d.dds)】：使用 sRGB 空间 + ETC1S 极限压缩
        magick "$dds_file" png:- | ktx create --format R8G8B8A8_SRGB --encode basis-lz --generate-mipmap - "$out_file"
    fi

    if [[ $? -eq 0 && -s "$out_file" ]]; then
        echo "[OK] $out_file"
    else
        echo "[FAIL] $dds_file" >&2
        rm -f "$out_file"
    fi
}

export -f convert_file

# 扫描 local-game-assets 和 test 下的所有 .dds 文件并并行转换
find local-game-assets test -type f -iname "*.dds" -print0 | xargs -0 -P "$JOBS" -I {} bash -c 'convert_file "$@"' _ {}

echo "=== 批量转换完成 ==="

