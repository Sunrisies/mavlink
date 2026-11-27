"""Refresh the source message inventory; does not generate unreviewed translations."""
import concurrent.futures
import json
import re
import urllib.request
from pathlib import Path

COMMIT = '1511f27194f1dcc3728270883047bdf022b3fd53'
FILES = [
    'Rover/AP_Arming_Rover.cpp', 'Rover/failsafe.cpp', 'Rover/fence.cpp',
    'Rover/GCS_MAVLink_Rover.cpp', 'Rover/mode.cpp', 'Rover/mode_auto.cpp',
    'libraries/AP_Arming/AP_Arming.cpp', 'libraries/AP_GPS/AP_GPS.cpp',
    'libraries/AP_Compass/AP_Compass.cpp', 'libraries/AP_BattMonitor/AP_BattMonitor.cpp',
    'libraries/AC_Fence/AC_Fence.cpp', 'libraries/GCS_MAVLink/MissionItemProtocol.cpp',
    'libraries/AP_NavEKF3/AP_NavEKF3_Control.cpp', 'libraries/AP_NavEKF3/AP_NavEKF3_core.cpp',
    'libraries/AP_NavEKF3/AP_NavEKF3_Measurements.cpp',
]
def extract(path):
    url = f'https://raw.githubusercontent.com/ArduPilot/ardupilot/{COMMIT}/{path}'
    source = urllib.request.urlopen(url, timeout=30).read().decode()
    pattern = r'(?:GCS_SEND_TEXT|send_text|check_failed|pre_arm_check_failed)\s*\([^;]*?"((?:\\.|[^"\\])*)"'
    return [{'template':m.group(1), 'path':path, 'line':source.count('\n',0,m.start())+1} for m in re.finditer(pattern, source)]
with concurrent.futures.ThreadPoolExecutor(max_workers=5) as pool:
    messages = [message for group in pool.map(extract, FILES) for message in group]
target=Path(__file__).resolve().parents[1]/'src/data/flight-message-inventory.json'
target.parent.mkdir(parents=True, exist_ok=True)
target.write_text(json.dumps({'commit':COMMIT, 'scope':FILES, 'messages':messages},ensure_ascii=False,indent=2)+'\n',encoding='utf-8')
print(f'{len(messages)} templates extracted from {len(FILES)} source files; translations require review')
