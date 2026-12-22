#!/usr/bin/env python3
"""
Creates the initial ISO_VERIFICATION_STATUS.toml with all requirements at level 0
SINGLE FILE - this will be the only file updated with progress
"""

import toml
from pathlib import Path
from datetime import datetime
import sys

def load_compliance_matrix(matrix_path):
    """Load the immutable matrix to extract requirement IDs"""
    print(f"Loading immutable matrix: {matrix_path}")
    with open(matrix_path, 'r', encoding='utf-8') as f:
        matrix = toml.load(f)
    
    total_features = matrix['metadata']['total_features']
    print(f"Total requirements in matrix: {total_features}")
    return matrix

def extract_all_requirement_ids(matrix):
    """Extract all requirement IDs from the matrix"""
    all_ids = []
    
    for section_key, section_data in matrix.items():
        if section_key.startswith('section_') and 'requirements' in section_data:
            for req in section_data['requirements']:
                all_ids.append(req['id'])
    
    print(f"IDs extracted: {len(all_ids)}")
    return sorted(all_ids)

def create_initial_status(matrix, requirement_ids):
    """Create the initial structure of the status file"""
    status_data = {
        'metadata': {
            'last_updated': datetime.now().isoformat(),
            'matrix_version': matrix['metadata']['version'],
            'total_requirements': len(requirement_ids),
            'note': 'This is the ONLY status file. Do NOT create copies or duplicates.',
            'warning': 'Only this file is modified. The ISO_COMPLIANCE_MATRIX.toml matrix is IMMUTABLE.'
        }
    }
    
    # Initialize status for each requirement at level 0
    print("Initializing requirement status...")
    for req_id in requirement_ids:
        # Use the "status.{id}" format for a flat structure in TOML
        status_key = f'status."{req_id}"'
        status_data[status_key] = {
            'level': 0,                    # Level 0 = Not implemented
            'implementation': '',          # Path to the code (empty initially)
            'test_file': '',              # Path to the test (empty initially)  
            'verified': False,            # False until level 3+
            'last_checked': 'never',      # Timestamp of last verification
            'notes': 'Pending verification'
        }
    
    # Add initial statistics
    status_data['statistics'] = {
        'level_0_count': len(requirement_ids),  # All at level 0 initially
        'level_1_count': 0,
        'level_2_count': 0,
        'level_3_count': 0,
        'level_4_count': 0,
        'average_level': 0.0,
        'compliance_percentage': 0.0,
        'last_calculated': datetime.now().isoformat()
    }
    
    return status_data

def save_status_file(status_data, output_path):
    """Save the single status file"""
    print(f"Saving status file: {output_path}")
    
    with open(output_path, 'w', encoding='utf-8') as f:
        # Header with important warnings
        f.write("# ISO 32000-1:2008 Verification Status\n")
        f.write("# SINGLE STATUS FILE - DO NOT CREATE COPIES\n")
        f.write("# This is the ONLY file modified for tracking\n")
        f.write("# The ISO_COMPLIANCE_MATRIX.toml matrix is IMMUTABLE\n")
        f.write(f"# Generated: {datetime.now().isoformat()}\n")
        f.write(f"# Total requirements: {status_data['metadata']['total_requirements']}\n\n")
        
        toml.dump(status_data, f)
    
    print(f"✓ Status file created: {output_path}")

def main():
    # Fixed paths - ALWAYS the same
    script_dir = Path(__file__).parent
    project_root = script_dir.parent
    matrix_path = project_root / "ISO_COMPLIANCE_MATRIX.toml"
    status_path = project_root / "ISO_VERIFICATION_STATUS.toml"
    
    print("=== Initial Status File Creation ===")
    print(f"Matrix (immutable): {matrix_path}")
    print(f"Status (modifiable): {status_path}")
    
    if not matrix_path.exists():
        print(f"ERROR: matrix not found: {matrix_path}")
        print("Run first: python3 scripts/convert_json_to_matrix.py")
        sys.exit(1)
    
    if status_path.exists():
        response = input(f"WARNING: {status_path} already exists. Overwrite? (y/N): ")
        if response.lower() != 'y':
            print("Operation cancelled.")
            sys.exit(0)
    
    # Load the immutable matrix
    matrix = load_compliance_matrix(matrix_path)
    
    # Extract requirement IDs
    requirement_ids = extract_all_requirement_ids(matrix)
    
    # Create the initial status
    print(f"\nCreating initial status for {len(requirement_ids)} requirements...")
    status_data = create_initial_status(matrix, requirement_ids)
    
    # Save the single status file
    save_status_file(status_data, status_path)
    
    print(f"\n✓ Initial status file created")
    print(f"✓ All {len(requirement_ids)} requirements initialized at level 0")
    print(f"✓ Status saved to: {status_path}")
    
    print("\nNext steps:")
    print("1. Modify Rust code to read both files")
    print("2. Fix unit tests")
    print("3. Create status update scripts")

if __name__ == '__main__':
    main()