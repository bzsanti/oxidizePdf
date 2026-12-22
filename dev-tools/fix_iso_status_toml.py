#!/usr/bin/env python3
"""
Script to repair the corrupted ISO_VERIFICATION_STATUS.toml file.
Fixes keys with multiple levels of escaping.
"""

import re
import sys
from pathlib import Path

def fix_toml_keys(content):
    """
    Fixes the corrupted keys with multiple escapes.
    Converts: ["status.\\\\\\\\\\\\\\\"10.1\\\\\\\\\\\\\\\""]
    Into: ["status.10.1"]
    """
    # Find all the corrupted keys and extract only the number/identifier
    pattern = r'\["status\.[\\\"]*([0-9.]+)[\\\"]*"\]'
    
    def replacement(match):
        # Extract only the clean identifier
        clean_id = match.group(1)
        return f'["status.{clean_id}"]'
    
    # Apply the fix
    fixed_content = re.sub(pattern, replacement, content)
    
    # Alternative pattern for more complex cases
    alt_pattern = r'\["status\..*?([0-9]+(?:\.[0-9]+)*).*?"\]'
    lines = fixed_content.split('\n')
    
    for i, line in enumerate(lines):
        if '"status.' in line and '\\' in line:
            # Look for numbers in the line
            numbers = re.findall(r'\b([0-9]+(?:\.[0-9]+)*)\b', line)
            if numbers:
                # Use the first number found as the ID
                clean_id = numbers[0]
                lines[i] = f'["status.{clean_id}"]'
    
    return '\n'.join(lines)

def backup_file(filepath):
    """Create a backup of the original file"""
    backup_path = filepath.with_suffix(filepath.suffix + '.backup')
    backup_path.write_text(filepath.read_text())
    return backup_path

def main():
    # Find the ISO_VERIFICATION_STATUS.toml file
    project_root = Path(__file__).parent.parent
    status_file = project_root / "ISO_VERIFICATION_STATUS.toml"
    
    if not status_file.exists():
        print(f"❌ Error: {status_file} not found")
        sys.exit(1)
    
    print(f"📄 Processing: {status_file}")
    
    # Create backup
    backup_path = backup_file(status_file)
    print(f"💾 Backup created: {backup_path}")
    
    # Read content
    content = status_file.read_text()
    
    # Show a sample of corrupted keys
    corrupted_keys = re.findall(r'\["status\.[^]]+\]', content)[:5]
    if corrupted_keys:
        print("\n🔍 Corrupted keys found (sample):")
        for key in corrupted_keys:
            print(f"  {key}")
    
    # Apply the fixes
    print("\n🔧 Applying fixes...")
    fixed_content = fix_toml_keys(content)
    
    # Check whether changes were made
    changes_made = content != fixed_content
    
    if changes_made:
        # Write the fixed file
        status_file.write_text(fixed_content)
        
        # Show a sample of fixed keys
        fixed_keys = re.findall(r'\["status\.[^]]+\]', fixed_content)[:5]
        print("\n✅ Fixed keys (sample):")
        for key in fixed_keys:
            print(f"  {key}")
        
        print(f"\n✅ File repaired successfully: {status_file}")
    else:
        print("\n🤔 No corrupted keys found to fix")
    
    # Count total entries
    status_entries = len(re.findall(r'\["status\.[^]]+\]', fixed_content))
    print(f"\n📊 Total status entries: {status_entries}")

if __name__ == "__main__":
    main()