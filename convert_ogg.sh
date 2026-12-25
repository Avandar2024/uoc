#!/usr/bin/env bash

find local-game-assets -type f -iname "*.ogg" -print0 | xargs -0 -P 8 -I {} bash -c '
    ogg_file="$1"
    opus_file="${ogg_file%.*}.opus"

    # 断点续传：如果已存在且非空则跳过
    if [[ -s "$opus_file" ]]; then
        exit 0
    fi

    # 转换为 112k VBR Opus（游戏 BGM 黄金甜点码率，兼顾交响乐细节与极小体积）
    if ffmpeg -y -loglevel error -i "$ogg_file" -c:a libopus -b:a 112k -vbr on -compression_level 10 "$opus_file"; then
        echo "[OK] $opus_file"
    else
        echo "[FAIL] $ogg_file" >&2
        rm -f "$opus_file"
    fi
' _ {}

