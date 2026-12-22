#!/usr/bin/env python3
"""
Script to update the ISO requirement verification status.
IMPORTANT: It only modifies ISO_VERIFICATION_STATUS.toml, NEVER the matrix.
"""

import toml
from pathlib import Path
from datetime import datetime
import sys
import argparse

# SINGLE FILES - ALWAYS the same (from the project root directory)
import os
script_dir = Path(__file__).parent
project_root = script_dir.parent
MATRIX_FILE = project_root / "ISO_COMPLIANCE_MATRIX.toml"  # READ ONLY
STATUS_FILE = project_root / "ISO_VERIFICATION_STATUS.toml"  # READ/WRITE ONLY

def load_current_status():
    """Load the current verification status"""
    if not Path(STATUS_FILE).exists():
        print(f"ERROR: {STATUS_FILE} not found")
        sys.exit(1)
    
    with open(STATUS_FILE, 'r', encoding='utf-8') as f:
        return toml.load(f)

def update_requirement_status(req_id, level, implementation="", test_file="", notes=""):
    """Update the status of one specific requirement"""
    print(f"📝 Updating requirement {req_id} to level {level}")
    
    status_data = load_current_status()
    
    # Validate level
    if level not in [0, 1, 2, 3, 4]:
        print(f"ERROR: Level {level} invalid. Must be 0-4")
        return False
    
    # Update the requirement status - use the correct format without escapes  
    if 'status' not in status_data:
        print("ERROR: 'status' section not found in the file")
        return False
        
    if req_id not in status_data['status']:
        print(f"ERROR: Requirement {req_id} not found in the status")
        print(f"🔍 Looking for key: {req_id}")
        # Debug: show the first available keys
        available_keys = list(status_data['status'].keys())[:5]
        print(f"🔍 First status keys: {available_keys}")
        return False
    
    status_data['status'][req_id]['level'] = level
    status_data['status'][req_id]['verified'] = level >= 3
    status_data['status'][req_id]['last_checked'] = datetime.now().isoformat()
    
    if implementation:
        status_data['status'][req_id]['implementation'] = implementation
    if test_file:
        status_data['status'][req_id]['test_file'] = test_file
    if notes:
        status_data['status'][req_id]['notes'] = notes
    
    # Update metadata
    status_data['metadata']['last_updated'] = datetime.now().isoformat()
    
    # Recalculate statistics
    recalculate_statistics(status_data)
    
    # Save IN THE SAME FILE
    with open(STATUS_FILE, 'w', encoding='utf-8') as f:
        f.write("# ISO 32000-1:2008 Verification Status\n")
        f.write("# SINGLE STATUS FILE - DO NOT CREATE COPIES\n")
        f.write("# This is the ONLY file modified for tracking\n")
        f.write("# The ISO_COMPLIANCE_MATRIX.toml matrix is IMMUTABLE\n")
        f.write(f"# Updated: {datetime.now().isoformat()}\n\n")
        
        toml.dump(status_data, f)
    
    print(f"✅ Requirement {req_id} updated to level {level}")
    return True

def recalculate_statistics(status_data):
    """Recalculate the statistics based on the current status"""
    level_counts = [0, 0, 0, 0, 0]  # levels 0-4
    total_level = 0
    total_requirements = 0
    
    if 'status' in status_data:
        for req_id, req_status in status_data['status'].items():
            level = req_status.get('level', 0)
            if 0 <= level <= 4:
                level_counts[level] += 1
                total_level += level
                total_requirements += 1
    
    average_level = total_level / total_requirements if total_requirements > 0 else 0.0
    
    status_data['statistics'] = {
        'level_0_count': level_counts[0],
        'level_1_count': level_counts[1],
        'level_2_count': level_counts[2],
        'level_3_count': level_counts[3],
        'level_4_count': level_counts[4],
        'average_level': round(average_level, 3),
        'compliance_percentage': round((average_level / 4.0) * 100.0, 2),
        'last_calculated': datetime.now().isoformat(),
    }

def show_requirement_status(req_id):
    """Show the current status of a requirement"""
    status_data = load_current_status()
    status_key = f'status.\\\\\\\\\\\\\\"{req_id}\\\\\\\\\\\\\\"'
    
    # Debug: show available keys containing the ID
    matching_keys = [k for k in status_data.keys() if req_id in k]
    if matching_keys:
        print(f"🔍 Keys containing '{req_id}': {matching_keys[:3]}...")
    
    if status_key not in status_data:
        print(f"❌ Requirement {req_id} not found")
        print(f"🔍 Looking for key: {status_key}")
        # Look for similar keys
        similar_keys = [k for k in status_data.keys() if k.startswith('status.')][:5]
        print(f"🔍 First status keys: {similar_keys}")
        return
    
    req_status = status_data[status_key]
    print(f"\n📋 Status of requirement {req_id}:")
    print(f"   Level: {req_status['level']}")
    print(f"   Verified: {req_status['verified']}")
    print(f"   Implementation: {req_status['implementation'] or 'N/A'}")
    print(f"   Test: {req_status['test_file'] or 'N/A'}")
    print(f"   Last verification: {req_status['last_checked']}")
    print(f"   Notes: {req_status['notes']}")

def show_overall_statistics():
    """Show overall statistics"""
    status_data = load_current_status()
    stats = status_data['statistics']
    
    print("\n📊 ISO Compliance Statistics")
    print("=" * 40)
    print(f"Total requirements: {stats['level_0_count'] + stats['level_1_count'] + stats['level_2_count'] + stats['level_3_count'] + stats['level_4_count']}")
    print(f"Level 0 (No impl.): {stats['level_0_count']}")
    print(f"Level 1 (Code): {stats['level_1_count']}")
    print(f"Level 2 (PDF): {stats['level_2_count']}")
    print(f"Level 3 (Verified): {stats['level_3_count']}")
    print(f"Level 4 (ISO compliant): {stats['level_4_count']}")
    print(f"Average level: {stats['average_level']}")
    print(f"Compliance: {stats['compliance_percentage']}%")
    print(f"Last update: {stats['last_calculated']}")

def main():
    parser = argparse.ArgumentParser(description='Update the ISO verification status')
    parser.add_argument('--req-id', help='Requirement ID (e.g. 7.5.2.1)')
    parser.add_argument('--level', type=int, choices=[0,1,2,3,4], help='New level (0-4)')
    parser.add_argument('--implementation', help='Path to the implementation code')
    parser.add_argument('--test-file', help='Path to the test file')
    parser.add_argument('--notes', help='Additional notes')
    parser.add_argument('--show', help='Show the status of a requirement')
    parser.add_argument('--stats', action='store_true', help='Show overall statistics')
    
    args = parser.parse_args()
    
    # Verify that the status file exists
    script_dir = Path(__file__).parent
    project_root = script_dir.parent
    
    # Change to the project directory
    import os
    os.chdir(project_root)
    
    if args.stats:
        show_overall_statistics()
    elif args.show:
        show_requirement_status(args.show)
    elif args.req_id and args.level is not None:
        update_requirement_status(
            args.req_id, 
            args.level,
            args.implementation or "",
            args.test_file or "",
            args.notes or ""
        )
    else:
        print("Usage:")
        print("  python3 scripts/update_verification_status.py --req-id 7.5.2.1 --level 3")
        print("  python3 scripts/update_verification_status.py --show 7.5.2.1")
        print("  python3 scripts/update_verification_status.py --stats")
        
        # Show examples
        print("\nExamples:")
        print("  # Mark a requirement as implemented with code")
        print("  python3 scripts/update_verification_status.py --req-id 7.5.2.1 --level 1 --implementation src/document.rs:156")
        print("\n  # Mark as verified with a test")
        print("  python3 scripts/update_verification_status.py --req-id 7.5.2.1 --level 3 --test-file tests/iso_verification/test_catalog.rs")
        print("\n  # Show the current status")
        print("  python3 scripts/update_verification_status.py --show 7.5.2.1")

if __name__ == '__main__':
    main()